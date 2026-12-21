/*
 * USB network adapters: phones sharing their connection ("USB tethering")
 * and USB Ethernet dongles. Four protocols:
 *   CDC-ECM  plain Ethernet frames on a bulk pair (Linux gadgets, dongles);
 *   CDC-NCM  frames packed into NTB blocks (Android 12+ tethering, newer
 *            dongles);
 *   RNDIS    Microsoft's protocol used by older Android tethering: frames
 *            wrapped in a 44-byte header, set up with encapsulated control
 *            messages;
 *   ipheth   iPhone Personal Hotspot: raw frames, two bytes of padding in
 *            front of each received one.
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
#define CLASS_VENDOR 0xFF
#define SUBCLASS_ECM 0x06
#define SUBCLASS_NCM 0x0D
#define CS_INTERFACE 0x24
#define FUNC_ETHERNET 0x0F
#define REQ_SET_INTERFACE 11
#define REQ_SET_PACKET_FILTER 0x43
#define ECM_FILTER 0x0E /* directed, broadcast, all multicast */

#define NCM_GET_NTB_PARAMETERS 0x80
#define NCM_SET_NTB_FORMAT 0x84
#define NCM_SET_NTB_INPUT_SIZE 0x86
#define NCM_FUNC 0x1A
#define NCM_CAP_NTB_INPUT_8 0x20
#define NCM_NTH16 0x484D434EU /* "NCMH" */
#define NCM_NDP16 0x304D434EU /* "NCM0" */
#define NCM_NDP16_CRC 0x314D434EU
#define NCM_NTH_LEN 12
#define NCM_NDP_LEN 16 /* one datagram and the terminating entry */

#define APPLE_VENDOR 0x05AC
#define IPHETH_SUBCLASS 0xFD
#define IPHETH_PROTOCOL 0x01
#define IPHETH_GET_MAC 0x00
#define IPHETH_PAD 2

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

enum proto { PROTO_ECM, PROTO_NCM, PROTO_RNDIS, PROTO_IPHETH };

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
  uint16_t ncm_seq;
  uint16_t ncm_divisor, ncm_remainder, ncm_align; /* where outgoing NDPs and datagrams may start */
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
  uint8_t ncm_caps;
  struct usbfn_ep in, out;
};

static bool is_rndis(const struct usbfn_iface *i) {
  return (i->cls == CLASS_WIRELESS && i->subclass == 0x01 && i->protocol == 0x03) ||
         (i->cls == CLASS_COMM && i->subclass == 0x02 && i->protocol == 0xFF) ||
         (i->cls == CLASS_MISC && i->subclass == 0x04 && i->protocol == 0x01);
}

static bool is_ipheth(const struct usbfn_iface *i) {
  return i->cls == CLASS_VENDOR && i->subclass == IPHETH_SUBCLASS && i->protocol == IPHETH_PROTOCOL;
}

/* A byte of a class-specific functional descriptor of the control interface. */
static uint8_t functional(const struct usbfn_iface *i, uint8_t subtype, uint8_t at) {
  const uint8_t *p = i->extra;
  for (uint16_t off = 0; off + 3 <= i->extra_len && p[off] >= 3; off = (uint16_t)(off + p[off])) {
    if (p[off + 1] == CS_INTERFACE && p[off + 2] == subtype && at < p[off] && off + at < i->extra_len) return p[off + at];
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

static bool hit(const struct usbfn_iface *i, enum proto proto) {
  switch (proto) {
  case PROTO_ECM: return i->cls == CLASS_COMM && i->subclass == SUBCLASS_ECM && i->alt == 0;
  case PROTO_NCM: return i->cls == CLASS_COMM && i->subclass == SUBCLASS_NCM && i->alt == 0;
  case PROTO_RNDIS: return is_rndis(i) && i->alt == 0;
  default: return is_ipheth(i) && i->alt == 1;
  }
}

static bool find(const struct usbfn_configs *cfgs, enum proto proto, struct match *m) {
  struct usbfn_iface ifs[16];
  for (unsigned c = 0; c < cfgs->count; c++) {
    unsigned n = usbfn_interfaces(cfgs->desc[c], cfgs->len[c], ifs, 16);
    for (unsigned i = 0; i < n; i++) {
      const struct usbfn_iface *ctl = &ifs[i];
      if (!hit(ctl, proto)) continue;
      memset(m, 0, sizeof(*m));
      m->proto = proto;
      m->config = cfgs->desc[c][5];
      m->ctrl_iface = ctl->number;
      if (proto == PROTO_IPHETH) {
        /* the vendor interface carries the data itself, in alternate setting 1 */
        struct usbfn_iface only = *ctl;
        only.cls = CLASS_DATA;
        if (data_pair(&only, 1, 1, m)) return true;
        continue;
      }
      if (proto == PROTO_ECM || proto == PROTO_NCM) m->mac_string = functional(ctl, FUNC_ETHERNET, 3);
      if (proto == PROTO_NCM) m->ncm_caps = functional(ctl, NCM_FUNC, 5);
      if (data_pair(ifs, n, proto == PROTO_RNDIS ? 0 : 1, m)) return true;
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

/* ---------------------------------------------------------------- NCM */

static uint16_t le16(const uint8_t *p) { return (uint16_t)(p[0] | p[1] << 8); }

static void put16(uint8_t *p, uint16_t v) {
  p[0] = (uint8_t)v;
  p[1] = (uint8_t)(v >> 8);
}

/* Asks for NTB16 blocks no larger than one receive buffer and learns how
   outgoing datagrams must be aligned. */
static bool ncm_init(struct usbnet *n, const struct match *m) {
  uint8_t params[28];
  if (usbfn_control(n->dev, 0xA1, NCM_GET_NTB_PARAMETERS, 0, m->ctrl_iface, params, sizeof(params)) < 28) return false;
  uint16_t formats = le16(params + 2);
  uint32_t in_max = le32(params + 4);
  n->ncm_divisor = le16(params + 20);
  n->ncm_remainder = le16(params + 22);
  n->ncm_align = le16(params + 24);
  if (n->ncm_divisor == 0 || n->ncm_divisor > 64) n->ncm_divisor = 4;
  if (n->ncm_align < 4 || n->ncm_align > 64) n->ncm_align = 4;
  n->ncm_remainder %= n->ncm_divisor;
  if (formats & 2) usbfn_control(n->dev, 0x21, NCM_SET_NTB_FORMAT, 0, m->ctrl_iface, NULL, 0);
  uint8_t size[8] = {0};
  put32(size, in_max < BUF_SIZE ? in_max : BUF_SIZE);
  uint16_t size_len = m->ncm_caps & NCM_CAP_NTB_INPUT_8 ? 8 : 4;
  if (in_max > BUF_SIZE && usbfn_control(n->dev, 0x21, NCM_SET_NTB_INPUT_SIZE, 0, m->ctrl_iface, size, size_len) < 0) {
    kprintf("[usbnet] NCM: urządzenie nie przyjęło bloku %u B\n", BUF_SIZE);
  }
  return true;
}

static uint32_t ncm_wrap(struct usbnet *n, uint8_t *buf, uint32_t len) {
  uint32_t ndp_at = (NCM_NTH_LEN + n->ncm_align - 1) / n->ncm_align * n->ncm_align;
  uint32_t at = ndp_at + NCM_NDP_LEN;
  while (at % n->ncm_divisor != n->ncm_remainder) at++;
  memset(buf, 0, at);
  put32(buf, NCM_NTH16);
  put16(buf + 4, NCM_NTH_LEN);
  put16(buf + 6, n->ncm_seq++);
  put16(buf + 8, (uint16_t)(at + len));
  put16(buf + 10, (uint16_t)ndp_at);
  uint8_t *ndp = buf + ndp_at;
  put32(ndp, NCM_NDP16);
  put16(ndp + 4, NCM_NDP_LEN);
  put16(ndp + 8, (uint16_t)at);
  put16(ndp + 10, (uint16_t)len);
  return at;
}

static void ncm_receive(struct usbnet *n, const uint8_t *buf, uint32_t len) {
  if (len < NCM_NTH_LEN || le32(buf) != NCM_NTH16) return;
  uint32_t ndp = le16(buf + 10);
  for (int hops = 0; ndp != 0 && hops < 8 && ndp + 8 <= len; hops++) {
    const uint8_t *p = buf + ndp;
    uint32_t sig = le32(p), ndp_len = le16(p + 4);
    if ((sig != NCM_NDP16 && sig != NCM_NDP16_CRC) || ndp_len < 8 || ndp + ndp_len > len) return;
    for (uint32_t e = 8; e + 4 <= ndp_len; e += 4) {
      uint32_t at = le16(p + e), dlen = le16(p + e + 2);
      if (at == 0 || dlen == 0) break;
      if (sig == NCM_NDP16_CRC && dlen > 4) dlen -= 4;
      if (at + dlen <= len) pkt_deliver(n->pkt, 0, buf + at, dlen);
    }
    ndp = le16(p + 6);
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
  uint32_t header = n->proto == PROTO_RNDIS ? RNDIS_HEADER : n->proto == PROTO_NCM ? NCM_NTH_LEN + 64 + NCM_NDP_LEN + 64 : 0;
  if (len + header + 1 > BUF_SIZE) return false;
  int slot = -1;
  for (int i = 0; i < TX_BUFS && slot < 0; i++) {
    if (!(n->tx_busy & (1U << i))) slot = i;
  }
  if (slot < 0) return false;
  uint8_t *buf = n->tx[slot];
  if (n->proto == PROTO_NCM) {
    header = ncm_wrap(n, buf, len);
  } else if (header) {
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
  if (n->proto == PROTO_NCM) put16(buf + 8, (uint16_t)total);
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
    switch (n->proto) {
    case PROTO_RNDIS: rndis_receive(n, n->rx[tag], len); break;
    case PROTO_NCM: ncm_receive(n, n->rx[tag], len); break;
    case PROTO_IPHETH:
      if (len > IPHETH_PAD) pkt_deliver(n->pkt, 0, n->rx[tag] + IPHETH_PAD, len - IPHETH_PAD);
      break;
    default: pkt_deliver(n->pkt, 0, n->rx[tag], len);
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
  switch (m->proto) {
  case PROTO_RNDIS:
    if (!rndis_init(n, mac)) {
      kprintf("[usbnet] %04x:%04x: RNDIS nie odpowiada\n", info->vendor, info->product);
      return false;
    }
    break;
  case PROTO_IPHETH:
    if (usbfn_control(n->dev, 0x01, REQ_SET_INTERFACE, m->data_alt, m->data_iface, NULL, 0) < 0) return false;
    if (usbfn_control(n->dev, 0xC0, IPHETH_GET_MAC, 0, m->data_iface, mac, 6) != 6) mac[5] = (uint8_t)info->product;
    break;
  default:
    if (!ecm_mac(n, m->mac_string, mac)) mac[5] = (uint8_t)info->product;
    if (m->proto == PROTO_NCM) {
      usbfn_control(n->dev, 0x01, REQ_SET_INTERFACE, 0, m->data_iface, NULL, 0);
      if (!ncm_init(n, m)) {
        kprintf("[usbnet] %04x:%04x: NCM nie odpowiada\n", info->vendor, info->product);
        return false;
      }
    }
    if (usbfn_control(n->dev, 0x01, REQ_SET_INTERFACE, m->data_alt, m->data_iface, NULL, 0) < 0) return false;
    usbfn_control(n->dev, 0x21, REQ_SET_PACKET_FILTER, ECM_FILTER, m->ctrl_iface, NULL, 0);
  }

  static const char *const models[] = {"CDC-ECM (Ethernet USB)", "CDC-NCM (tethering USB)", "RNDIS (tethering USB)",
                                       "iPhone (hotspot USB)"};
  const char *model = models[m->proto];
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
  bool apple = info->vendor == APPLE_VENDOR;
  if (!find(cfgs, PROTO_ECM, &m) && !find(cfgs, PROTO_NCM, &m) && !find(cfgs, PROTO_RNDIS, &m) &&
      !(apple && find(cfgs, PROTO_IPHETH, &m)))
    return false;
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
