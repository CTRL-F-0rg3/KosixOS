/*
 * USB network adapters: phones sharing their connection ("USB tethering")
 * and USB Ethernet dongles. Two protocols:
 *   CDC-ECM  plain Ethernet frames on a bulk pair (Linux gadgets, dongles);
 *   RNDIS    Microsoft's protocol used by Android tethering: frames wrapped
 *            in a 44-byte header, set up with encapsulated control messages.
 * Frames go to netd through the packet device layer (dev/pktdev.h).
 */
#include "arch.h"
#include "console.h"
#include "dev/pktdev.h"
#include "dev/usbfn.h"
#include "kstring.h"

#define MAX_NETS 4
#define RX_BUFS 8
#define TX_BUFS 16
#define BUF_SIZE 4096 /* one page: never crosses a 64 KiB boundary */
#define EP_IN 0
#define EP_OUT 1

#define CLASS_COMM 0x02
#define CLASS_DATA 0x0A
#define CLASS_WIRELESS 0xE0
#define CLASS_MISC 0xEF
#define SUBCLASS_ECM 0x06
#define CS_INTERFACE 0x24
#define FUNC_ETHERNET 0x0F
#define REQ_SET_INTERFACE 11
#define REQ_SET_PACKET_FILTER 0x43
#define ECM_FILTER 0x0E /* directed, broadcast, all multicast */

#define RNDIS_SEND 0x00
#define RNDIS_GET 0x01
#define RNDIS_MSG_PACKET 1
#define RNDIS_MSG_INIT 2
#define RNDIS_MSG_QUERY 4
#define RNDIS_MSG_SET 5
#define RNDIS_CMPLT 0x80000000U
#define RNDIS_HEADER 44
#define OID_PERMANENT_ADDRESS 0x01010101U
#define OID_PACKET_FILTER 0x0001010EU
#define RNDIS_FILTER 0x0000000BU /* directed, multicast, broadcast */
#define RNDIS_RESPONSE_TRIES 200
#define RNDIS_QUERY_BUFFER 48 /* some devices reject a query without room for the answer */

enum proto { PROTO_ECM, PROTO_RNDIS };

struct usbnet {
  bool used;
  struct usb_dev *dev;
  enum proto proto;
  int pkt;
  uint8_t ctrl_iface;
  uint32_t request;
  uint64_t rx_phys[RX_BUFS];
  uint8_t *rx[RX_BUFS];
  uint64_t tx_phys[TX_BUFS];
  uint8_t *tx[TX_BUFS];
  uint32_t tx_busy;
  uint16_t out_mps;
};

static struct usbnet g_nets[MAX_NETS];

static uint32_t le32(const uint8_t *p) { return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24; }

static void put32(uint8_t *p, uint32_t v) {
  p[0] = (uint8_t)v;
  p[1] = (uint8_t)(v >> 8);
  p[2] = (uint8_t)(v >> 16);
  p[3] = (uint8_t)(v >> 24);
}

/* ----------------------------------------------------------- matching */

struct match {
  enum proto proto;
  uint8_t config;
  uint8_t ctrl_iface;
  uint8_t data_iface;
  uint8_t data_alt;
  uint8_t mac_string;
  struct usbfn_ep in, out;
};

static bool is_rndis(const struct usbfn_iface *i) {
  return (i->cls == CLASS_WIRELESS && i->subclass == 0x01 && i->protocol == 0x03) ||
         (i->cls == CLASS_COMM && i->subclass == 0x02 && i->protocol == 0xFF) ||
         (i->cls == CLASS_MISC && i->subclass == 0x04 && i->protocol == 0x01);
}

static uint8_t ecm_mac_string(const struct usbfn_iface *i) {
  const uint8_t *p = i->extra;
  for (uint16_t off = 0; off + 4 <= i->extra_len && p[off] >= 2; off = (uint16_t)(off + p[off])) {
    if (p[off + 1] == CS_INTERFACE && p[off + 2] == FUNC_ETHERNET) return p[off + 3];
  }
  return 0;
}

/* A data interface (in the given alternate setting) with one bulk pair. */
static bool data_pair(const struct usbfn_iface *ifs, unsigned n, uint8_t alt, struct match *m) {
  for (unsigned i = 0; i < n; i++) {
    const struct usbfn_iface *d = &ifs[i];
    if (d->cls != CLASS_DATA || d->alt != alt) continue;
    bool in = false, out = false;
    for (unsigned e = 0; e < d->ep_count; e++) {
      if (d->eps[e].type != USBFN_BULK) continue;
      if (d->eps[e].addr & 0x80) {
        m->in = d->eps[e];
        in = true;
      } else {
        m->out = d->eps[e];
        out = true;
      }
    }
    if (in && out) {
      m->data_iface = d->number;
      m->data_alt = alt;
      return true;
    }
  }
  return false;
}

static bool find(const struct usbfn_configs *cfgs, enum proto proto, struct match *m) {
  struct usbfn_iface ifs[12];
  for (unsigned c = 0; c < cfgs->count; c++) {
    unsigned n = usbfn_interfaces(cfgs->desc[c], cfgs->len[c], ifs, 12);
    for (unsigned i = 0; i < n; i++) {
      const struct usbfn_iface *ctl = &ifs[i];
      bool hit = proto == PROTO_ECM ? (ctl->cls == CLASS_COMM && ctl->subclass == SUBCLASS_ECM) : is_rndis(ctl);
      if (!hit || ctl->alt != 0) continue;
      memset(m, 0, sizeof(*m));
      m->proto = proto;
      m->config = cfgs->desc[c][5];
      m->ctrl_iface = ctl->number;
      if (proto == PROTO_ECM) m->mac_string = ecm_mac_string(ctl);
      if (data_pair(ifs, n, proto == PROTO_ECM ? 1 : 0, m)) return true;
    }
  }
  return false;
}

/* -------------------------------------------------------------- RNDIS */

/* Sends an encapsulated message and waits for the completion of the same
   request; the reply lands in `reply` (up to `cap` bytes). */
static bool rndis_command(struct usbnet *n, uint8_t *msg, uint32_t len, uint8_t *reply, uint16_t cap) {
  uint32_t type = le32(msg);
  uint32_t id = ++n->request;
  put32(msg + 8, id);
  if (usbfn_control(n->dev, 0x21, RNDIS_SEND, 0, n->ctrl_iface, msg, (uint16_t)len) < 0) return false;
  for (int tries = 0; tries < RNDIS_RESPONSE_TRIES; tries++) {
    memset(reply, 0, cap);
    if (usbfn_control(n->dev, 0xA1, RNDIS_GET, 0, n->ctrl_iface, reply, cap) >= 0 && le32(reply) == (type | RNDIS_CMPLT) &&
        le32(reply + 8) == id) {
      return le32(reply + 12) == 0;
    }
    udelay(1000);
  }
  return false;
}

static bool rndis_init(struct usbnet *n, uint8_t mac[6]) {
  uint8_t msg[28 + RNDIS_QUERY_BUFFER], reply[256];
  memset(msg, 0, sizeof(msg));
  put32(msg, RNDIS_MSG_INIT);
  put32(msg + 4, 24);
  put32(msg + 12, 1);
  put32(msg + 16, 0);
  put32(msg + 20, BUF_SIZE);
  if (!rndis_command(n, msg, 24, reply, sizeof(reply))) return false;

  memset(msg, 0, sizeof(msg));
  put32(msg, RNDIS_MSG_QUERY);
  put32(msg + 4, sizeof(msg));
  put32(msg + 12, OID_PERMANENT_ADDRESS);
  put32(msg + 16, RNDIS_QUERY_BUFFER);
  put32(msg + 20, 20);
  if (!rndis_command(n, msg, sizeof(msg), reply, sizeof(reply))) return false;
  uint32_t at = 8 + le32(reply + 20);
  if (le32(reply + 16) < 6 || at + 6 > sizeof(reply)) return false;
  memcpy(mac, reply + at, 6);

  memset(msg, 0, sizeof(msg));
  put32(msg, RNDIS_MSG_SET);
  put32(msg + 4, 32);
  put32(msg + 12, OID_PACKET_FILTER);
  put32(msg + 16, 4);
  put32(msg + 20, 20);
  put32(msg + 28, RNDIS_FILTER);
  return rndis_command(n, msg, 32, reply, sizeof(reply));
}

/* One bulk transfer can carry several packet messages. */
static void rndis_receive(struct usbnet *n, const uint8_t *buf, uint32_t len) {
  uint32_t off = 0;
  while (off + RNDIS_HEADER <= len) {
    const uint8_t *m = buf + off;
    uint32_t msg_len = le32(m + 4);
    if (le32(m) != RNDIS_MSG_PACKET || msg_len < RNDIS_HEADER || off + msg_len > len) return;
    uint32_t data = 8 + le32(m + 8), data_len = le32(m + 12);
    if (data + data_len <= msg_len) pkt_deliver(n->pkt, 0, m + data, data_len);
    off += msg_len;
  }
}

/* ---------------------------------------------------------------- ECM */

static int hex_digit(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}

static bool ecm_mac(struct usbnet *n, uint8_t index, uint8_t mac[6]) {
  char text[32];
  if (usbfn_string(n->dev, index, text, sizeof(text)) != 12) return false;
  for (int i = 0; i < 6; i++) {
    int hi = hex_digit(text[2 * i]), lo = hex_digit(text[2 * i + 1]);
    if (hi < 0 || lo < 0) return false;
    mac[i] = (uint8_t)(hi << 4 | lo);
  }
  return true;
}

/* --------------------------------------------------------- data path */

static bool send(void *ctx, uint8_t type, const uint8_t *data, uint32_t len) {
  (void)type;
  struct usbnet *n = ctx;
  uint32_t header = n->proto == PROTO_RNDIS ? RNDIS_HEADER : 0;
  if (len + header + 1 > BUF_SIZE) return false;
  int slot = -1;
  for (int i = 0; i < TX_BUFS && slot < 0; i++) {
    if (!(n->tx_busy & (1U << i))) slot = i;
  }
  if (slot < 0) return false;
  uint8_t *buf = n->tx[slot];
  if (header) {
    memset(buf, 0, header);
    put32(buf, RNDIS_MSG_PACKET);
    put32(buf + 4, header + len);
    put32(buf + 8, header - 8);
    put32(buf + 12, len);
  }
  memcpy(buf + header, data, len);
  uint32_t total = header + len;
  /* A transfer that is a whole number of packets would need a zero-length
     packet to end; one byte of padding ends it instead. */
  if (n->out_mps && total % n->out_mps == 0) buf[total++] = 0;
  if (!usbfn_submit(n->dev, EP_OUT, n->tx_phys[slot], total, (uint64_t)slot)) return false;
  n->tx_busy |= 1U << slot;
  return true;
}

static const struct pkt_ops g_ops = {.send = send};

static void complete(void *ctx, unsigned ep, uint64_t tag, int status, uint32_t len) {
  struct usbnet *n = ctx;
  if (ep == EP_OUT) {
    n->tx_busy &= ~(1U << tag);
    return;
  }
  if (status == 0 && len > 0) {
    if (n->proto == PROTO_RNDIS) {
      rndis_receive(n, n->rx[tag], len);
    } else {
      pkt_deliver(n->pkt, 0, n->rx[tag], len);
    }
  }
  usbfn_submit(n->dev, EP_IN, n->rx_phys[tag], BUF_SIZE, tag);
}

static void release(struct usbnet *n) {
  for (int i = 0; i < RX_BUFS; i++) usbfn_free(n->rx_phys[i], 1);
  for (int i = 0; i < TX_BUFS; i++) usbfn_free(n->tx_phys[i], 1);
  memset(n, 0, sizeof(*n));
}

static void gone(void *ctx) {
  struct usbnet *n = ctx;
  pkt_unregister(n->pkt);
  release(n);
}

static bool start(struct usbnet *n, const struct match *m, const struct usb_info *info) {
  for (int i = 0; i < RX_BUFS; i++) {
    if ((n->rx[i] = usbfn_alloc(&n->rx_phys[i], 1)) == NULL) return false;
  }
  for (int i = 0; i < TX_BUFS; i++) {
    if ((n->tx[i] = usbfn_alloc(&n->tx_phys[i], 1)) == NULL) return false;
  }
  if (!usbfn_set_config(n->dev, m->config)) return false;
  struct usbfn_ep eps[2] = {m->in, m->out};
  if (!usbfn_bind(n->dev, &usbnet_driver, n, eps, 2)) return false;
  n->out_mps = usbfn_mps(n->dev, EP_OUT);

  uint8_t mac[6] = {0x02, 0x4B, 0x58, 0x00, 0x00, 0x01};
  if (m->proto == PROTO_RNDIS) {
    if (!rndis_init(n, mac)) {
      kprintf("[usbnet] %04x:%04x: RNDIS nie odpowiada\n", info->vendor, info->product);
      return false;
    }
  } else {
    if (!ecm_mac(n, m->mac_string, mac)) mac[5] = (uint8_t)info->product;
    if (usbfn_control(n->dev, 0x01, REQ_SET_INTERFACE, m->data_alt, m->data_iface, NULL, 0) < 0) return false;
    usbfn_control(n->dev, 0x21, REQ_SET_PACKET_FILTER, ECM_FILTER, m->ctrl_iface, NULL, 0);
  }

  const char *model = m->proto == PROTO_RNDIS ? "RNDIS (tethering USB)" : "CDC-ECM (Ethernet USB)";
  n->pkt = pkt_register(PKT_ETHERNET, "usbnet", model, info->vendor, info->product, &g_ops, n);
  if (n->pkt < 0) return false;
  pkt_set_addr(n->pkt, mac);
  pkt_set_link(n->pkt, true);
  for (int i = 0; i < RX_BUFS; i++) usbfn_submit(n->dev, EP_IN, n->rx_phys[i], BUF_SIZE, (uint64_t)i);
  kprintf("[usbnet] %04x:%04x: %s, MAC %02x:%02x:%02x:%02x:%02x:%02x\n", info->vendor, info->product, model, mac[0],
          mac[1], mac[2], mac[3], mac[4], mac[5]);
  return true;
}

static bool probe(struct usb_dev *d, const struct usb_info *info, const struct usbfn_configs *cfgs) {
  struct match m;
  if (!find(cfgs, PROTO_ECM, &m) && !find(cfgs, PROTO_RNDIS, &m)) return false;
  struct usbnet *n = NULL;
  for (int i = 0; i < MAX_NETS && n == NULL; i++) {
    if (!g_nets[i].used) n = &g_nets[i];
  }
  if (n == NULL) return false;
  memset(n, 0, sizeof(*n));
  n->used = true;
  n->dev = d;
  n->proto = m.proto;
  n->ctrl_iface = m.ctrl_iface;
  n->pkt = -1;
  if (start(n, &m, info)) return true;
  if (n->pkt >= 0) pkt_unregister(n->pkt);
  release(n);
  return false;
}

const struct usbfn_driver usbnet_driver = {
    .name = "usbnet",
    .kind = USB_DRIVER_NET,
    .probe = probe,
    .complete = complete,
    .gone = gone,
};
