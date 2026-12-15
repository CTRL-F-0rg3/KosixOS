/*
 * USB Bluetooth adapters (class E0/01/01). The kernel only moves HCI packets:
 * commands go out on ep0, events come in on an interrupt endpoint, ACL data
 * on a bulk pair. Everything above HCI lives in btd.
 *
 * Adapters that need vendor firmware first (most Intel and Realtek ones)
 * answer the basic commands but cannot connect until it is loaded; loading
 * it is not done here yet.
 */
#include "arch.h"
#include "console.h"
#include "dev/pktdev.h"
#include "dev/usbfn.h"
#include "kstring.h"

#define MAX_ADAPTERS 2
#define EVT_BUFS 4
#define ACL_BUFS 4
#define TX_BUFS 8
#define BUF_SIZE 4096
#define EP_EVENT 0
#define EP_ACL_IN 1
#define EP_ACL_OUT 2

#define HCI_EVENT_HEADER 2
#define HCI_ACL_HEADER 4

/* USB splits HCI packets at endpoint boundaries and may also merge them:
   a stream is cut back into packets by the lengths in their headers. */
struct stream {
  uint8_t type;
  uint8_t buf[PKT_MAX_LEN];
  uint32_t have;
  uint32_t skip; /* bytes left of a packet too large to keep */
};

struct adapter {
  bool used;
  struct usb_dev *dev;
  int pkt;
  uint8_t iface;
  uint16_t event_mps;
  uint64_t evt_phys[EVT_BUFS], acl_phys[ACL_BUFS], tx_phys[TX_BUFS];
  uint8_t *evt[EVT_BUFS], *acl[ACL_BUFS], *tx[TX_BUFS];
  uint32_t tx_busy;
  struct stream events, data;
};

static struct adapter g_adapters[MAX_ADAPTERS];

static uint32_t packet_size(const struct stream *s) {
  if (s->type == PKT_HCI_EVENT) {
    return s->have >= HCI_EVENT_HEADER ? HCI_EVENT_HEADER + s->buf[1] : 0;
  }
  return s->have >= HCI_ACL_HEADER ? HCI_ACL_HEADER + (uint32_t)(s->buf[2] | s->buf[3] << 8) : 0;
}

static void stream_feed(struct adapter *a, struct stream *s, const uint8_t *p, uint32_t len) {
  uint32_t header = s->type == PKT_HCI_EVENT ? HCI_EVENT_HEADER : HCI_ACL_HEADER;
  while (len > 0) {
    if (s->skip) {
      uint32_t n = len < s->skip ? len : s->skip;
      s->skip -= n;
      p += n;
      len -= n;
      continue;
    }
    uint32_t want = packet_size(s);
    if (want == 0) want = header;
    uint32_t n = want - s->have;
    if (n > len) n = len;
    memcpy(s->buf + s->have, p, n);
    s->have += n;
    p += n;
    len -= n;
    uint32_t size = packet_size(s);
    if (size == 0) continue;
    if (size > sizeof(s->buf)) {
      s->skip = size - s->have;
      s->have = 0;
    } else if (s->have == size) {
      pkt_deliver(a->pkt, s->type, s->buf, size);
      s->have = 0;
    }
  }
}

static bool send(void *ctx, uint8_t type, const uint8_t *data, uint32_t len) {
  struct adapter *a = ctx;
  if (type == PKT_HCI_COMMAND) {
    return len >= 3 && len <= 258 && usbfn_control(a->dev, 0x20, 0, 0, a->iface, (void *)data, (uint16_t)len) >= 0;
  }
  if (type != PKT_HCI_ACL || len < HCI_ACL_HEADER || len > BUF_SIZE) return false;
  for (int i = 0; i < TX_BUFS; i++) {
    if (a->tx_busy & (1U << i)) continue;
    memcpy(a->tx[i], data, len);
    if (!usbfn_submit(a->dev, EP_ACL_OUT, a->tx_phys[i], len, (uint64_t)i)) return false;
    a->tx_busy |= 1U << i;
    return true;
  }
  return false;
}

static const struct pkt_ops g_ops = {.send = send};

static void complete(void *ctx, unsigned ep, uint64_t tag, int status, uint32_t len) {
  struct adapter *a = ctx;
  if (ep == EP_ACL_OUT) {
    a->tx_busy &= ~(1U << tag);
    return;
  }
  if (ep == EP_EVENT) {
    if (status == 0) stream_feed(a, &a->events, a->evt[tag], len);
    usbfn_submit(a->dev, EP_EVENT, a->evt_phys[tag], a->event_mps, tag);
  } else {
    if (status == 0) stream_feed(a, &a->data, a->acl[tag], len);
    usbfn_submit(a->dev, EP_ACL_IN, a->acl_phys[tag], BUF_SIZE, tag);
  }
}

static void release(struct adapter *a) {
  for (int i = 0; i < EVT_BUFS; i++) usbfn_free(a->evt_phys[i], 1);
  for (int i = 0; i < ACL_BUFS; i++) usbfn_free(a->acl_phys[i], 1);
  for (int i = 0; i < TX_BUFS; i++) usbfn_free(a->tx_phys[i], 1);
  memset(a, 0, sizeof(*a));
}

static void gone(void *ctx) {
  struct adapter *a = ctx;
  pkt_unregister(a->pkt);
  release(a);
}

struct match {
  uint8_t config, iface;
  struct usbfn_ep eps[3];
};

static bool find(const struct usbfn_configs *cfgs, struct match *m) {
  struct usbfn_iface ifs[12];
  for (unsigned c = 0; c < cfgs->count; c++) {
    unsigned n = usbfn_interfaces(cfgs->desc[c], cfgs->len[c], ifs, 12);
    for (unsigned i = 0; i < n; i++) {
      const struct usbfn_iface *f = &ifs[i];
      if (f->cls != 0xE0 || f->subclass != 0x01 || f->protocol != 0x01 || f->alt != 0) continue;
      bool evt = false, in = false, out = false;
      for (unsigned e = 0; e < f->ep_count; e++) {
        const struct usbfn_ep *ep = &f->eps[e];
        bool dir_in = ep->addr & 0x80;
        if (ep->type == USBFN_INTERRUPT && dir_in) {
          m->eps[EP_EVENT] = *ep;
          evt = true;
        } else if (ep->type == USBFN_BULK && dir_in) {
          m->eps[EP_ACL_IN] = *ep;
          in = true;
        } else if (ep->type == USBFN_BULK) {
          m->eps[EP_ACL_OUT] = *ep;
          out = true;
        }
      }
      if (evt && in && out) {
        m->config = cfgs->desc[c][5];
        m->iface = f->number;
        return true;
      }
    }
  }
  return false;
}

static bool start(struct adapter *a, const struct match *m, const struct usb_info *info) {
  for (int i = 0; i < EVT_BUFS; i++) {
    if ((a->evt[i] = usbfn_alloc(&a->evt_phys[i], 1)) == NULL) return false;
  }
  for (int i = 0; i < ACL_BUFS; i++) {
    if ((a->acl[i] = usbfn_alloc(&a->acl_phys[i], 1)) == NULL) return false;
  }
  for (int i = 0; i < TX_BUFS; i++) {
    if ((a->tx[i] = usbfn_alloc(&a->tx_phys[i], 1)) == NULL) return false;
  }
  if (!usbfn_set_config(a->dev, m->config)) return false;
  if (!usbfn_bind(a->dev, &btusb_driver, a, m->eps, 3)) return false;
  a->event_mps = usbfn_mps(a->dev, EP_EVENT);
  if (a->event_mps == 0) a->event_mps = 16;

  a->pkt = pkt_register(PKT_HCI, "btusb", "Bluetooth USB", info->vendor, info->product, &g_ops, a);
  if (a->pkt < 0) return false;
  pkt_set_link(a->pkt, true);
  for (int i = 0; i < EVT_BUFS; i++) usbfn_submit(a->dev, EP_EVENT, a->evt_phys[i], a->event_mps, (uint64_t)i);
  for (int i = 0; i < ACL_BUFS; i++) usbfn_submit(a->dev, EP_ACL_IN, a->acl_phys[i], BUF_SIZE, (uint64_t)i);
  kprintf("[btusb] %04x:%04x: adapter Bluetooth\n", info->vendor, info->product);
  return true;
}

static bool probe(struct usb_dev *d, const struct usb_info *info, const struct usbfn_configs *cfgs) {
  struct match m;
  memset(&m, 0, sizeof(m));
  if (!find(cfgs, &m)) return false;
  struct adapter *a = NULL;
  for (int i = 0; i < MAX_ADAPTERS && a == NULL; i++) {
    if (!g_adapters[i].used) a = &g_adapters[i];
  }
  if (a == NULL) return false;
  memset(a, 0, sizeof(*a));
  a->used = true;
  a->dev = d;
  a->iface = m.iface;
  a->pkt = -1;
  a->events.type = PKT_HCI_EVENT;
  a->data.type = PKT_HCI_ACL;
  if (start(a, &m, info)) return true;
  if (a->pkt >= 0) pkt_unregister(a->pkt);
  release(a);
  return false;
}

const struct usbfn_driver btusb_driver = {
  .name = "btusb",
  .kind = USB_DRIVER_BLUETOOTH,
  .probe = probe,
  .complete = complete,
  .gone = gone,
};
