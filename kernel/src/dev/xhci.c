#include "dev/usb.h"
#include "console.h"
#include "dev/hid.h"
#include "dev/pci.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "x86.h"
#include <stdbool.h>
#include <stdint.h>

#define TRB_NORMAL 1
#define TRB_SETUP 2
#define TRB_DATA 3
#define TRB_STATUS 4
#define TRB_LINK 6
#define TRB_ENABLE_SLOT 9
#define TRB_DISABLE_SLOT 10
#define TRB_ADDRESS_DEVICE 11
#define TRB_CONFIGURE_EP 12
#define TRB_EVALUATE_CTX 13
#define TRB_TRANSFER_EVENT 32
#define TRB_COMMAND_COMPLETION 33
#define TRB_PORT_STATUS_CHANGE 34

#define TRB_CYCLE (1U << 0)
#define TRB_TOGGLE (1U << 1)
#define TRB_ISP (1U << 2)
#define TRB_IOC (1U << 5)
#define TRB_IDT (1U << 6)
#define TRB_DIR_IN (1U << 16)

#define CC_SUCCESS 1
#define CC_SHORT_PACKET 13

#define PORTSC_CCS (1U << 0)
#define PORTSC_PED (1U << 1)
#define PORTSC_PR (1U << 4)
#define PORTSC_PP (1U << 9)
#define PORTSC_CHANGES (0x7FU << 17)
#define PORTSC_PRC (1U << 21)

#define RING_TRBS 256
#define MAX_USB_DEVS 16
#define REPORT_BUF 64

struct trb {
  uint64_t param;
  uint32_t status;
  uint32_t control;
};

struct ring {
  volatile struct trb *trbs;
  uint64_t phys;
  uint32_t enq;
  uint32_t cycle;
};

struct usb_dev {
  bool active;
  uint8_t slot;
  uint8_t port;
  uint8_t speed;
  uint8_t dci;
  uint16_t mps;
  struct ring ep0;
  struct ring intr;
  uint64_t out_ctx;
  uint64_t in_ctx;
  uint64_t buf_phys;
  uint8_t *buf;
  hid_dev_t hid;
};

struct xhci {
  bool ready;
  volatile uint8_t *cap;
  volatile uint8_t *op;
  volatile uint8_t *rt;
  volatile uint32_t *db;
  uint32_t max_slots;
  uint32_t max_ports;
  uint32_t ctx_size;
  volatile uint64_t *dcbaa;
  struct ring cmd;
  volatile struct trb *events;
  uint64_t events_phys;
  uint32_t ev_deq;
  uint32_t ev_cycle;
  struct usb_dev devs[MAX_USB_DEVS];
  bool port_dirty;
};

static struct xhci g_hc;

static inline uint32_t rd32(volatile uint8_t *base, uint32_t off) { return *(volatile uint32_t *)(base + off); }
static inline void wr32(volatile uint8_t *base, uint32_t off, uint32_t v) { *(volatile uint32_t *)(base + off) = v; }
static inline void wr64(volatile uint8_t *base, uint32_t off, uint64_t v) {
  *(volatile uint32_t *)(base + off) = (uint32_t)v;
  *(volatile uint32_t *)(base + off + 4) = (uint32_t)(v >> 32);
}

static void delay_us(unsigned us) {
  for (unsigned i = 0; i < us; i++) io_wait();
}

static void delay_ms(unsigned ms) { delay_us(ms * 1000U); }

static void *alloc_dma(uint64_t *phys, uint64_t pages) {
  *phys = pmm_alloc_pages_zeroed(pages);
  return *phys ? phys_to_virt(*phys) : NULL;
}

static bool ring_init(struct ring *r) {
  r->trbs = alloc_dma(&r->phys, 1);
  if (r->trbs == NULL) return false;
  r->enq = 0;
  r->cycle = 1;
  r->trbs[RING_TRBS - 1].param = r->phys;
  r->trbs[RING_TRBS - 1].status = 0;
  r->trbs[RING_TRBS - 1].control = (TRB_LINK << 10) | TRB_TOGGLE;
  return true;
}

static uint64_t ring_push(struct ring *r, uint64_t param, uint32_t status, uint32_t control) {
  volatile struct trb *t = &r->trbs[r->enq];
  uint64_t phys = r->phys + (uint64_t)r->enq * sizeof(struct trb);
  t->param = param;
  t->status = status;
  __asm__ volatile("" ::: "memory");
  t->control = (control & ~TRB_CYCLE) | r->cycle;
  if (++r->enq == RING_TRBS - 1) {
    volatile struct trb *link = &r->trbs[RING_TRBS - 1];
    link->control = (link->control & ~TRB_CYCLE) | r->cycle;
    r->enq = 0;
    r->cycle ^= 1;
  }
  return phys;
}

static volatile uint32_t *ctx_at(uint64_t base_phys, unsigned index) {
  return (volatile uint32_t *)((uint8_t *)phys_to_virt(base_phys) + index * g_hc.ctx_size);
}

static struct usb_dev *dev_by_slot(uint8_t slot) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (g_hc.devs[i].active && g_hc.devs[i].slot == slot) return &g_hc.devs[i];
  }
  return NULL;
}

static void queue_report(struct usb_dev *d) {
  ring_push(&d->intr, d->buf_phys, d->mps, (TRB_NORMAL << 10) | TRB_IOC | TRB_ISP);
  g_hc.db[d->slot] = d->dci;
}

static void handle_transfer(volatile struct trb *ev) {
  uint8_t slot = ev->control >> 24;
  uint8_t dci = (ev->control >> 16) & 0x1F;
  uint32_t cc = ev->status >> 24;
  struct usb_dev *d = dev_by_slot(slot);
  if (d == NULL || dci != d->dci) return;
  if (cc == CC_SUCCESS || cc == CC_SHORT_PACKET) {
    uint32_t len = d->mps - (ev->status & 0xFFFFFF);
    hid_report(&d->hid, d->buf, len);
  }
  queue_report(d);
}

static void ev_advance(void) {
  if (++g_hc.ev_deq == RING_TRBS) {
    g_hc.ev_deq = 0;
    g_hc.ev_cycle ^= 1;
  }
  wr64(g_hc.rt, 0x20 + 0x18, (g_hc.events_phys + g_hc.ev_deq * sizeof(struct trb)) | (1ULL << 3));
}

static bool ev_next(struct trb *out) {
  volatile struct trb *ev = &g_hc.events[g_hc.ev_deq];
  if ((ev->control & TRB_CYCLE) != g_hc.ev_cycle) return false;
  out->param = ev->param;
  out->status = ev->status;
  out->control = ev->control;
  ev_advance();
  return true;
}

static void dispatch_async(struct trb *ev) {
  uint32_t type = (ev->control >> 10) & 0x3F;
  if (type == TRB_TRANSFER_EVENT) {
    handle_transfer(ev);
  } else if (type == TRB_PORT_STATUS_CHANGE) {
    g_hc.port_dirty = true;
  }
}

static bool wait_event(uint32_t type, uint64_t trb_phys, struct trb *out) {
  for (unsigned spin = 0; spin < 2000000U; spin++) {
    struct trb ev;
    if (!ev_next(&ev)) {
      io_wait();
      continue;
    }
    uint32_t t = (ev.control >> 10) & 0x3F;
    if (t == type && (trb_phys == 0 || ev.param == trb_phys)) {
      *out = ev;
      return true;
    }
    dispatch_async(&ev);
  }
  return false;
}

static int command(uint64_t param, uint32_t status, uint32_t control, uint8_t *slot_out) {
  uint64_t phys = ring_push(&g_hc.cmd, param, status, control);
  g_hc.db[0] = 0;
  struct trb ev;
  if (!wait_event(TRB_COMMAND_COMPLETION, phys, &ev)) return -1;
  if (slot_out) *slot_out = ev.control >> 24;
  return (ev.status >> 24) == CC_SUCCESS ? 0 : -(int)(ev.status >> 24);
}

static int control(struct usb_dev *d, uint8_t req_type, uint8_t req, uint16_t value, uint16_t index,
                   uint64_t data_phys, uint16_t len) {
  uint64_t setup = (uint64_t)req_type | ((uint64_t)req << 8) | ((uint64_t)value << 16) |
                   ((uint64_t)index << 32) | ((uint64_t)len << 48);
  bool in = (req_type & 0x80) != 0;
  uint32_t trt = len == 0 ? 0 : (in ? 3U : 2U);
  ring_push(&d->ep0, setup, 8, (TRB_SETUP << 10) | TRB_IDT | (trt << 16));
  if (len > 0) ring_push(&d->ep0, data_phys, len, (TRB_DATA << 10) | (in ? TRB_DIR_IN : 0));
  uint64_t status_trb =
      ring_push(&d->ep0, 0, 0, (TRB_STATUS << 10) | TRB_IOC | ((len > 0 && in) ? 0 : TRB_DIR_IN));
  g_hc.db[d->slot] = 1;
  struct trb ev;
  if (!wait_event(TRB_TRANSFER_EVENT, status_trb, &ev)) return -1;
  uint32_t cc = ev.status >> 24;
  return (cc == CC_SUCCESS || cc == CC_SHORT_PACKET) ? 0 : -(int)cc;
}

static uint16_t default_mps(uint8_t speed) {
  switch (speed) {
    case 3: return 64;
    case 4: return 512;
    default: return 8;
  }
}

static uint32_t interval_for(uint8_t speed, uint8_t b_interval) {
  if (speed == 3 || speed == 4) {
    uint32_t v = b_interval == 0 ? 0 : (uint32_t)b_interval - 1U;
    return v > 15 ? 15 : v;
  }
  uint32_t frames = b_interval == 0 ? 1 : b_interval;
  uint32_t micro = frames * 8U;
  uint32_t v = 0;
  while ((1U << (v + 1)) <= micro && v < 10) v++;
  return v < 3 ? 3 : v;
}

static bool port_reset(unsigned port) {
  uint32_t off = 0x400 + 0x10 * (port - 1);
  uint32_t sc = rd32(g_hc.op, off);
  if (!(sc & PORTSC_CCS)) return false;
  if (!(sc & PORTSC_PED)) {
    wr32(g_hc.op, off, (sc & PORTSC_PP) | PORTSC_PR);
    for (int i = 0; i < 500; i++) {
      delay_ms(1);
      sc = rd32(g_hc.op, off);
      if (sc & PORTSC_PRC) break;
    }
    delay_ms(10);
  }
  sc = rd32(g_hc.op, off);
  wr32(g_hc.op, off, (sc & PORTSC_PP) | (sc & PORTSC_CHANGES));
  return (rd32(g_hc.op, off) & PORTSC_PED) != 0;
}

static struct usb_dev *alloc_dev(void) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (!g_hc.devs[i].active) {
      memset(&g_hc.devs[i], 0, sizeof(g_hc.devs[i]));
      return &g_hc.devs[i];
    }
  }
  return NULL;
}

static int address_device(struct usb_dev *d) {
  uint8_t slot;
  if (command(0, 0, TRB_ENABLE_SLOT << 10, &slot) != 0 || slot == 0) return -1;
  d->slot = slot;
  if (!alloc_dma(&d->out_ctx, 1) || !alloc_dma(&d->in_ctx, 1) || !ring_init(&d->ep0)) return -1;
  g_hc.dcbaa[slot] = d->out_ctx;

  volatile uint32_t *icc = ctx_at(d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(d->in_ctx, 1);
  volatile uint32_t *ep0 = ctx_at(d->in_ctx, 2);
  icc[1] = (1U << 0) | (1U << 1);
  sl[0] = (1U << 27) | ((uint32_t)d->speed << 20);
  sl[1] = (uint32_t)d->port << 16;
  ep0[1] = (3U << 1) | (4U << 3) | ((uint32_t)default_mps(d->speed) << 16);
  ep0[2] = (uint32_t)d->ep0.phys | 1U;
  ep0[3] = (uint32_t)(d->ep0.phys >> 32);
  ep0[4] = 8;
  return command(d->in_ctx, 0, (TRB_ADDRESS_DEVICE << 10) | ((uint32_t)slot << 24), NULL);
}

static int fix_mps0(struct usb_dev *d, uint16_t mps) {
  if (mps == 0 || mps == default_mps(d->speed)) return 0;
  volatile uint32_t *icc = ctx_at(d->in_ctx, 0);
  volatile uint32_t *ep0 = ctx_at(d->in_ctx, 2);
  icc[0] = 0;
  icc[1] = 1U << 1;
  ep0[1] = (ep0[1] & 0xFFFF) | ((uint32_t)mps << 16);
  return command(d->in_ctx, 0, (TRB_EVALUATE_CTX << 10) | ((uint32_t)d->slot << 24), NULL);
}

struct hid_iface {
  uint8_t number;
  uint8_t subclass;
  uint8_t protocol;
  uint8_t ep_addr;
  uint16_t ep_mps;
  uint8_t ep_interval;
  uint16_t report_len;
};

static bool find_hid(const uint8_t *cfg, uint16_t total, struct hid_iface *out) {
  struct hid_iface cur = {0};
  bool in_hid = false;
  for (uint16_t off = 0; off + 2 <= total && cfg[off] >= 2; off += cfg[off]) {
    const uint8_t *p = cfg + off;
    if (p[1] == 4 && cfg[off] >= 9) {
      if (in_hid && cur.ep_addr) break;
      in_hid = p[5] == 3;
      memset(&cur, 0, sizeof(cur));
      cur.number = p[2];
      cur.subclass = p[6];
      cur.protocol = p[7];
    } else if (p[1] == 0x21 && in_hid && cfg[off] >= 9) {
      cur.report_len = (uint16_t)(p[7] | (p[8] << 8));
    } else if (p[1] == 5 && in_hid && (p[2] & 0x80) && (p[3] & 3) == 3 && !cur.ep_addr) {
      cur.ep_addr = p[2];
      cur.ep_mps = (uint16_t)((p[4] | (p[5] << 8)) & 0x7FF);
      cur.ep_interval = p[6];
    }
  }
  if (in_hid && cur.ep_addr) {
    *out = cur;
    return true;
  }
  return false;
}

static int configure_interrupt(struct usb_dev *d, const struct hid_iface *h) {
  d->dci = (uint8_t)((h->ep_addr & 0x0F) * 2 + 1);
  d->mps = h->ep_mps > REPORT_BUF ? REPORT_BUF : h->ep_mps;
  if (!ring_init(&d->intr)) return -1;

  volatile uint32_t *icc = ctx_at(d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(d->in_ctx, 1);
  volatile uint32_t *ep = ctx_at(d->in_ctx, 1 + d->dci);
  icc[0] = 0;
  icc[1] = (1U << 0) | (1U << d->dci);
  sl[0] = (sl[0] & ~(0x1FU << 27)) | ((uint32_t)d->dci << 27);
  ep[0] = interval_for(d->speed, h->ep_interval) << 16;
  ep[1] = (3U << 1) | (7U << 3) | ((uint32_t)h->ep_mps << 16);
  ep[2] = (uint32_t)d->intr.phys | 1U;
  ep[3] = (uint32_t)(d->intr.phys >> 32);
  ep[4] = ((uint32_t)h->ep_mps << 16) | h->ep_mps;
  return command(d->in_ctx, 0, (TRB_CONFIGURE_EP << 10) | ((uint32_t)d->slot << 24), NULL);
}

static bool setup_device(struct usb_dev *d, uint8_t *scratch, uint64_t scratch_phys) {
  if (address_device(d) != 0) return false;
  if (control(d, 0x80, 6, 0x0100, 0, scratch_phys, 8) != 0 || fix_mps0(d, scratch[7]) != 0) return false;
  if (control(d, 0x80, 6, 0x0100, 0, scratch_phys, 18) != 0) return false;
  uint16_t vid = (uint16_t)(scratch[8] | (scratch[9] << 8));
  uint16_t pid = (uint16_t)(scratch[10] | (scratch[11] << 8));
  if (control(d, 0x80, 6, 0x0200, 0, scratch_phys, 9) != 0) return false;
  uint16_t total = (uint16_t)(scratch[2] | (scratch[3] << 8));
  if (total > 4096) total = 4096;
  if (control(d, 0x80, 6, 0x0200, 0, scratch_phys, total) != 0) return false;
  uint8_t config_value = scratch[5];

  struct hid_iface h;
  if (!find_hid(scratch, total, &h)) {
    kprintf("[usb] port %u: device %04x:%04x is not HID, ignored\n", d->port, vid, pid);
    return false;
  }
  if (control(d, 0x00, 9, config_value, 0, 0, 0) != 0) return false;

  bool keyboard = h.subclass == 1 && h.protocol == 1;
  if (keyboard) {
    control(d, 0x21, 0x0B, 0, h.number, 0, 0);
    control(d, 0x21, 0x0A, 0, h.number, 0, 0);
    hid_init_keyboard(&d->hid);
  } else {
    uint16_t len = h.report_len ? h.report_len : 256;
    if (len > 4096) len = 4096;
    if (control(d, 0x81, 6, 0x2200, h.number, scratch_phys, len) != 0 ||
        !hid_init_pointer(&d->hid, scratch, len)) {
      kprintf("[usb] port %u: unsupported HID report layout\n", d->port);
      return false;
    }
  }

  if (configure_interrupt(d, &h) != 0) return false;
  d->buf = alloc_dma(&d->buf_phys, 1);
  if (d->buf == NULL) return false;
  kprintf("[usb] port %u: %s %04x:%04x speed=%u slot=%u\n", d->port, keyboard ? "keyboard" : "pointer",
          vid, pid, d->speed, d->slot);
  return true;
}

static void enumerate_port(unsigned port) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (g_hc.devs[i].active && g_hc.devs[i].port == port) return;
  }
  if (!port_reset(port)) return;
  struct usb_dev *d = alloc_dev();
  if (d == NULL) return;
  d->port = (uint8_t)port;
  d->speed = (rd32(g_hc.op, 0x400 + 0x10 * (port - 1)) >> 10) & 0xF;

  uint64_t scratch_phys;
  uint8_t *scratch = alloc_dma(&scratch_phys, 1);
  if (scratch == NULL) return;
  if (setup_device(d, scratch, scratch_phys)) {
    d->active = true;
    queue_report(d);
  }
  pmm_free_page(scratch_phys);
}

static void scan_ports(void) {
  g_hc.port_dirty = false;
  for (unsigned port = 1; port <= g_hc.max_ports; port++) {
    uint32_t off = 0x400 + 0x10 * (port - 1);
    uint32_t sc = rd32(g_hc.op, off);
    if (!(sc & PORTSC_CCS)) {
      for (int i = 0; i < MAX_USB_DEVS; i++) {
        struct usb_dev *d = &g_hc.devs[i];
        if (d->active && d->port == port) {
          d->active = false;
          g_hc.dcbaa[d->slot] = 0;
          command(0, 0, (TRB_DISABLE_SLOT << 10) | ((uint32_t)d->slot << 24), NULL);
          kprintf("[usb] port %u: disconnected\n", port);
        }
      }
    }
    if (sc & PORTSC_CHANGES) wr32(g_hc.op, off, (sc & PORTSC_PP) | (sc & PORTSC_CHANGES));
    if (sc & PORTSC_CCS) enumerate_port(port);
  }
}

static void bios_handoff(void) {
  uint32_t xecp = (rd32(g_hc.cap, 0x10) >> 16) << 2;
  while (xecp) {
    uint32_t v = rd32(g_hc.cap, xecp);
    if ((v & 0xFF) == 1) {
      wr32(g_hc.cap, xecp, v | (1U << 24));
      for (int i = 0; i < 1000 && (rd32(g_hc.cap, xecp) & (1U << 16)); i++) delay_ms(1);
      wr32(g_hc.cap, xecp + 4, rd32(g_hc.cap, xecp + 4) & 0xFFFF1FEEU);
      return;
    }
    uint32_t next = (v >> 8) & 0xFF;
    xecp = next ? xecp + (next << 2) : 0;
  }
}

static bool controller_init(const pci_dev_t *pdev) {
  uint64_t bar = pci_bar(pdev, 0);
  pci_enable_bus_master(pdev);
  g_hc.cap = vmm_map_mmio(bar, 0x10000);
  if (g_hc.cap == NULL) return false;
  bios_handoff();

  uint32_t caplen = g_hc.cap[0];
  uint32_t hcs1 = rd32(g_hc.cap, 4);
  uint32_t hcs2 = rd32(g_hc.cap, 8);
  uint32_t hcc1 = rd32(g_hc.cap, 0x10);
  g_hc.op = g_hc.cap + caplen;
  g_hc.rt = g_hc.cap + (rd32(g_hc.cap, 0x18) & ~0x1FU);
  g_hc.db = (volatile uint32_t *)(g_hc.cap + (rd32(g_hc.cap, 0x14) & ~0x3U));
  g_hc.max_slots = hcs1 & 0xFF;
  g_hc.max_ports = hcs1 >> 24;
  g_hc.ctx_size = (hcc1 & (1U << 2)) ? 64 : 32;

  wr32(g_hc.op, 0, rd32(g_hc.op, 0) & ~1U);
  for (int i = 0; i < 100 && !(rd32(g_hc.op, 4) & 1U); i++) delay_ms(1);
  wr32(g_hc.op, 0, 1U << 1);
  for (int i = 0; i < 1000 && (rd32(g_hc.op, 0) & (1U << 1)); i++) delay_ms(1);
  for (int i = 0; i < 1000 && (rd32(g_hc.op, 4) & (1U << 11)); i++) delay_ms(1);
  if (rd32(g_hc.op, 4) & (1U << 11)) return false;

  wr32(g_hc.op, 0x38, g_hc.max_slots);
  uint64_t dcbaa_phys;
  g_hc.dcbaa = alloc_dma(&dcbaa_phys, 1);
  if (g_hc.dcbaa == NULL) return false;

  uint32_t scratch = ((hcs2 >> 27) & 0x1F) | (((hcs2 >> 21) & 0x1F) << 5);
  if (scratch) {
    uint64_t arr_phys;
    volatile uint64_t *arr = alloc_dma(&arr_phys, 1);
    if (arr == NULL) return false;
    for (uint32_t i = 0; i < scratch; i++) arr[i] = pmm_alloc_pages_zeroed(1);
    g_hc.dcbaa[0] = arr_phys;
  }
  wr64(g_hc.op, 0x30, dcbaa_phys);

  if (!ring_init(&g_hc.cmd)) return false;
  wr64(g_hc.op, 0x18, g_hc.cmd.phys | 1U);

  uint64_t erst_phys;
  volatile uint64_t *erst = alloc_dma(&erst_phys, 1);
  g_hc.events = alloc_dma(&g_hc.events_phys, 1);
  if (erst == NULL || g_hc.events == NULL) return false;
  erst[0] = g_hc.events_phys;
  erst[1] = RING_TRBS;
  g_hc.ev_deq = 0;
  g_hc.ev_cycle = 1;
  wr32(g_hc.rt, 0x20 + 0x08, 1);
  wr64(g_hc.rt, 0x20 + 0x18, g_hc.events_phys);
  wr64(g_hc.rt, 0x20 + 0x10, erst_phys);
  wr32(g_hc.rt, 0x20 + 0x00, rd32(g_hc.rt, 0x20) | 3U);

  wr32(g_hc.op, 0, rd32(g_hc.op, 0) | 1U);
  for (int i = 0; i < 100 && (rd32(g_hc.op, 4) & 1U); i++) delay_ms(1);
  kprintf("[usb] xhci %02x:%02x.%u ports=%u slots=%u ctx=%u\n", pdev->bus, pdev->slot, pdev->func,
          g_hc.max_ports, g_hc.max_slots, g_hc.ctx_size);
  delay_ms(50);
  return true;
}

static bool find_xhci(const pci_dev_t *dev, void *ctx) {
  if (dev->class_code == 0x0C && dev->subclass == 0x03 && dev->prog_if == 0x30) {
    *(pci_dev_t *)ctx = *dev;
    ((pci_dev_t *)ctx)->vendor = dev->vendor ? dev->vendor : 1;
    return false;
  }
  return true;
}

void usb_init(void) {
  pci_dev_t dev = {0};
  pci_enumerate(find_xhci, &dev);
  if (dev.vendor == 0) {
    kprintf("[usb] no xhci controller\n");
    return;
  }
  if (!controller_init(&dev)) {
    kprintf("[usb] xhci init failed\n");
    return;
  }
  g_hc.ready = true;
  scan_ports();
}

void usb_poll(void) {
  if (!g_hc.ready) return;
  struct trb ev;
  while (ev_next(&ev)) dispatch_async(&ev);
  if (g_hc.port_dirty) scan_ports();
}
