/*
 * xHCI host controller driver (USB 1.1/2.0/3.x on one controller).
 *
 * Supports several controllers (PCH + Thunderbolt/USB-C), USB 2.0 and
 * USB 3.x hubs (docks, hub chips), HID keyboards / pointers with up to two
 * HID interfaces per device (wireless keyboard + mouse receivers) and USB
 * mass storage (Bulk-Only Transport + SCSI: pendrives, card readers, disks)
 * exported through the block layer.
 *
 * Everything runs in the "usb" kernel thread, woken by the controller's MSI
 * (polled every few milliseconds when it has none). That thread runs with
 * the big kernel lock held (it is dropped while it sleeps), so block
 * requests from other CPUs never meet a half-built ring.
 */
#include "dev/usb.h"
#include "dev/usbfn.h"
#include "arch.h"
#include "console.h"
#include "dev/blk.h"
#include "dev/hid.h"
#include "dev/pci.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "sched.h"
#include "tsk.h"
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
#define TRB_RESET_EP 14
#define TRB_SET_TR_DEQ 16
#define TRB_TRANSFER_EVENT 32
#define TRB_COMMAND_COMPLETION 33
#define TRB_PORT_STATUS_CHANGE 34

#define TRB_CYCLE (1U << 0)
#define TRB_TOGGLE (1U << 1)
#define TRB_ISP (1U << 2)
#define TRB_CHAIN (1U << 4)
#define TRB_IOC (1U << 5)
#define TRB_IDT (1U << 6)
#define TRB_DIR_IN (1U << 16)

#define CC_SUCCESS 1
#define CC_STALL 6
#define CC_SHORT_PACKET 13

#define USBCMD_INTE (1U << 2)
#define USBSTS_EINT (1U << 3)

#define PORTSC_CCS (1U << 0)
#define PORTSC_PED (1U << 1)
#define PORTSC_PR (1U << 4)
#define PORTSC_PP (1U << 9)
#define PORTSC_CHANGES (0x7FU << 17)
#define PORTSC_PRC (1U << 21)

#define SPEED_FULL 1
#define SPEED_LOW 2
#define SPEED_HIGH 3
#define SPEED_SUPER 4 /* 5 and up: SuperSpeedPlus */

#define RING_TRBS 256
#define MAX_HC 4
#define MAX_USB_DEVS 32
#define MAX_HID_IFACES 2
#define REPORT_BUF 64
#define HUB_POLL_MS 100
#define USB_THREAD_SLEEP_MS 2

/* hub class requests / features */
#define HUB_PORT_CONNECTION (1U << 0)
#define HUB_PORT_ENABLE (1U << 1)
#define HUB_PORT_RESET (1U << 4)
#define HUB_PORT_LOW_SPEED (1U << 9)
#define HUB_PORT_HIGH_SPEED (1U << 10)
#define FEAT_PORT_RESET 4
#define FEAT_PORT_POWER 8
#define FEAT_C_PORT_CONNECTION 16
#define FEAT_C_PORT_ENABLE 17
#define FEAT_C_PORT_SUSPEND 18
#define FEAT_C_PORT_OVER_CURRENT 19
#define FEAT_C_PORT_RESET 20
#define FEAT_C_PORT_LINK_STATE 25
#define FEAT_C_PORT_CONFIG_ERROR 26
#define FEAT_C_BH_PORT_RESET 29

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

struct xhci;

struct hid_ep {
  bool active;
  uint8_t dci;
  uint16_t mps;
  struct ring ring;
  uint64_t buf_phys;
  uint8_t *buf;
  hid_dev_t hid;
};

struct bulk_ep {
  uint8_t addr;
  uint8_t dci;
  uint16_t mps;
  uint8_t burst;
  struct ring ring;
};

/* USB mass storage, Bulk-Only Transport */
struct msc {
  bool active;
  uint8_t iface;
  uint8_t lun;
  struct bulk_ep in;
  struct bulk_ep out;
  uint32_t tag;
  uint32_t block_size;
  uint64_t blocks;
  int blk;
  uint64_t io_phys; /* CBW at 0, CSW at 64, small data from 512 */
  uint8_t *io;
  char model[48];
};

/* An endpoint of a function driver (usbfn.h) and its queued transfers. */
struct fn_ep {
  uint8_t dci;
  uint16_t mps;
  bool halted;
  struct ring ring;
  uint32_t lens[USBFN_QUEUE];
  uint64_t tags[USBFN_QUEUE];
  uint8_t head;
  uint8_t count;
};

struct usb_dev {
  bool active;
  struct xhci *hc;
  uint8_t slot;
  uint8_t port;   /* root hub port */
  uint8_t speed;
  uint8_t depth;  /* 0 = attached to a root port */
  uint32_t route;
  struct usb_dev *parent;
  uint8_t parent_port;
  uint8_t tt_slot;
  uint8_t tt_port;
  struct ring ep0;
  uint64_t out_ctx;
  uint64_t in_ctx;
  struct hid_ep eps[MAX_HID_IFACES];
  bool hub;
  uint8_t hub_ports;
  uint64_t hub_next_poll;
  struct msc msc;
  struct usb_info info;
  const struct usbfn_driver *fn;
  void *fn_ctx;
  struct fn_ep fn_eps[USBFN_EPS];
  unsigned fn_count;
  bool fn_halted;
};

static inline bool is_super(uint8_t speed) { return speed >= SPEED_SUPER; }

struct xhci {
  bool ready;
  uint8_t bus, slot, func;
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
  bool port_dirty;
  bool msi;
  uint8_t *scratch;
  uint64_t scratch_phys;
};

static struct xhci g_hcs[MAX_HC];
static unsigned g_hc_count;
static struct usb_dev g_devs[MAX_USB_DEVS];
static volatile bool g_usb_event;

static inline uint32_t rd32(volatile uint8_t *base, uint32_t off) { return *(volatile uint32_t *)(base + off); }
static inline void wr32(volatile uint8_t *base, uint32_t off, uint32_t v) { *(volatile uint32_t *)(base + off) = v; }
static inline void wr64(volatile uint8_t *base, uint32_t off, uint64_t v) {
  *(volatile uint32_t *)(base + off) = (uint32_t)v;
  *(volatile uint32_t *)(base + off + 4) = (uint32_t)(v >> 32);
}

static void *alloc_dma(uint64_t *phys, uint64_t pages) {
  *phys = pmm_alloc_pages_zeroed(pages);
  return *phys ? phys_to_virt(*phys) : NULL;
}

/* Sleeps when called from the usb thread, spins during early boot. */
static void usb_delay_ms(unsigned ms) {
  if (kthread_is_current()) {
    kthread_sleep_ms(ms);
  } else {
    mdelay(ms);
  }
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

static void ring_free(struct ring *r) {
  if (r->phys) pmm_free_page(r->phys);
  r->phys = 0;
  r->trbs = NULL;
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

static volatile uint32_t *ctx_at(struct xhci *hc, uint64_t base_phys, unsigned index) {
  return (volatile uint32_t *)((uint8_t *)phys_to_virt(base_phys) + index * hc->ctx_size);
}

static struct usb_dev *dev_by_slot(struct xhci *hc, uint8_t slot) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (g_devs[i].active && g_devs[i].hc == hc && g_devs[i].slot == slot) return &g_devs[i];
  }
  return NULL;
}

/* ------------------------------------------------------------ events */

static void fn_transfer(struct usb_dev *d, uint8_t dci, const struct trb *ev) {
  uint32_t cc = ev->status >> 24;
  for (unsigned i = 0; i < d->fn_count; i++) {
    struct fn_ep *e = &d->fn_eps[i];
    if (e->dci != dci || e->count == 0) continue;
    if (cc != CC_SUCCESS && cc != CC_SHORT_PACKET) {
      /* The endpoint halted; the USB thread resets it and fails what is queued. */
      e->halted = true;
      d->fn_halted = true;
      return;
    }
    uint32_t len = e->lens[e->head];
    uint64_t tag = e->tags[e->head];
    e->head = (uint8_t)((e->head + 1) % USBFN_QUEUE);
    e->count--;
    uint32_t residue = ev->status & 0xFFFFFF;
    d->fn->complete(d->fn_ctx, i, tag, 0, residue > len ? 0 : len - residue);
    return;
  }
}

static void queue_report(struct usb_dev *d, struct hid_ep *e) {
  ring_push(&e->ring, e->buf_phys, e->mps, (TRB_NORMAL << 10) | TRB_IOC | TRB_ISP);
  d->hc->db[d->slot] = e->dci;
}

static void handle_transfer(struct xhci *hc, const struct trb *ev) {
  uint8_t slot = ev->control >> 24;
  uint8_t dci = (ev->control >> 16) & 0x1F;
  uint32_t cc = ev->status >> 24;
  struct usb_dev *d = dev_by_slot(hc, slot);
  if (d == NULL) return;
  if (d->fn != NULL) {
    fn_transfer(d, dci, ev);
    return;
  }
  for (int i = 0; i < MAX_HID_IFACES; i++) {
    struct hid_ep *e = &d->eps[i];
    if (!e->active || e->dci != dci) continue;
    if (cc == CC_SUCCESS || cc == CC_SHORT_PACKET) {
      uint32_t len = e->mps - (ev->status & 0xFFFFFF);
      /* input queue is shared with syscalls */
      uint64_t f = irq_save();
      hid_report(&e->hid, e->buf, len);
      irq_restore(f);
    }
    queue_report(d, e);
    return;
  }
}

static void ev_advance(struct xhci *hc) {
  if (++hc->ev_deq == RING_TRBS) {
    hc->ev_deq = 0;
    hc->ev_cycle ^= 1;
  }
  wr64(hc->rt, 0x20 + 0x18, (hc->events_phys + hc->ev_deq * sizeof(struct trb)) | (1ULL << 3));
}

static bool ev_next(struct xhci *hc, struct trb *out) {
  volatile struct trb *ev = &hc->events[hc->ev_deq];
  if ((ev->control & TRB_CYCLE) != hc->ev_cycle) return false;
  out->param = ev->param;
  out->status = ev->status;
  out->control = ev->control;
  ev_advance(hc);
  return true;
}

static void dispatch_async(struct xhci *hc, struct trb *ev) {
  uint32_t type = (ev->control >> 10) & 0x3F;
  if (type == TRB_TRANSFER_EVENT) {
    handle_transfer(hc, ev);
  } else if (type == TRB_PORT_STATUS_CHANGE) {
    hc->port_dirty = true;
  }
}

static bool wait_event(struct xhci *hc, uint32_t type, uint64_t trb_phys, struct trb *out) {
  uint64_t start = tsc_ns();
  for (uint64_t spins = 0;; spins++) {
    struct trb ev;
    if (!ev_next(hc, &ev)) {
      if (tsc_hz() ? tsc_ns() - start > 2000000000ULL : spins > 4000000ULL) return false;
      udelay(1);
      continue;
    }
    uint32_t t = (ev.control >> 10) & 0x3F;
    if (t == type && (trb_phys == 0 || ev.param == trb_phys)) {
      *out = ev;
      return true;
    }
    dispatch_async(hc, &ev);
  }
}

static int command(struct xhci *hc, uint64_t param, uint32_t status, uint32_t control, uint8_t *slot_out) {
  uint64_t phys = ring_push(&hc->cmd, param, status, control);
  hc->db[0] = 0;
  struct trb ev;
  if (!wait_event(hc, TRB_COMMAND_COMPLETION, phys, &ev)) return -1;
  if (slot_out) *slot_out = ev.control >> 24;
  return (ev.status >> 24) == CC_SUCCESS ? 0 : -(int)(ev.status >> 24);
}

/* A transfer event of ep0 for one of the TRBs of the current request. */
static bool wait_control(struct usb_dev *d, const uint64_t trbs[3], struct trb *out) {
  struct xhci *hc = d->hc;
  uint64_t start = tsc_ns();
  for (uint64_t spins = 0;; spins++) {
    struct trb ev;
    if (!ev_next(hc, &ev)) {
      if (tsc_hz() ? tsc_ns() - start > 2000000000ULL : spins > 4000000ULL) return false;
      udelay(1);
      continue;
    }
    uint32_t t = (ev.control >> 10) & 0x3F;
    bool ours = t == TRB_TRANSFER_EVENT && (ev.control >> 24) == d->slot && ((ev.control >> 16) & 0x1F) == 1;
    if (ours && (ev.param == trbs[0] || ev.param == trbs[1] || ev.param == trbs[2])) {
      *out = ev;
      return true;
    }
    dispatch_async(hc, &ev);
  }
}

/* A stalled request halts ep0; it must be reset before the next one. */
static void control_recover(struct usb_dev *d) {
  uint32_t ids = ((uint32_t)d->slot << 24) | (1U << 16);
  command(d->hc, 0, 0, (TRB_RESET_EP << 10) | ids, NULL);
  uint64_t deq = d->ep0.phys + (uint64_t)d->ep0.enq * sizeof(struct trb);
  command(d->hc, deq | d->ep0.cycle, 0, (TRB_SET_TR_DEQ << 10) | ids, NULL);
}

static int control(struct usb_dev *d, uint8_t req_type, uint8_t req, uint16_t value, uint16_t index,
                   uint64_t data_phys, uint16_t len) {
  uint64_t setup = (uint64_t)req_type | ((uint64_t)req << 8) | ((uint64_t)value << 16) |
                   ((uint64_t)index << 32) | ((uint64_t)len << 48);
  bool in = (req_type & 0x80) != 0;
  uint32_t trt = len == 0 ? 0 : (in ? 3U : 2U);
  uint64_t trbs[3] = {0, 0, 0};
  trbs[0] = ring_push(&d->ep0, setup, 8, (TRB_SETUP << 10) | TRB_IDT | (trt << 16));
  if (len > 0) trbs[1] = ring_push(&d->ep0, data_phys, len, (TRB_DATA << 10) | (in ? TRB_DIR_IN : 0));
  trbs[2] = ring_push(&d->ep0, 0, 0, (TRB_STATUS << 10) | TRB_IOC | ((len > 0 && in) ? 0 : TRB_DIR_IN));
  if (trbs[1] == 0) trbs[1] = trbs[2];
  d->hc->db[d->slot] = 1;
  struct trb ev;
  if (!wait_control(d, trbs, &ev)) return -1;
  uint32_t cc = ev.status >> 24;
  if (ev.param == trbs[2] && (cc == CC_SUCCESS || cc == CC_SHORT_PACKET)) return 0;
  if (cc != CC_SUCCESS && cc != CC_SHORT_PACKET) {
    control_recover(d);
    return -(int)cc;
  }
  /* an early event on the data stage (short packet): the status stage follows */
  if (!wait_control(d, (uint64_t[3]){trbs[2], trbs[2], trbs[2]}, &ev)) return -1;
  cc = ev.status >> 24;
  return (cc == CC_SUCCESS || cc == CC_SHORT_PACKET) ? 0 : -(int)cc;
}

/* ----------------------------------------------------- device setup */

static const char *speed_name(uint8_t speed) {
  switch (speed) {
    case SPEED_LOW: return "LS";
    case SPEED_FULL: return "FS";
    case SPEED_HIGH: return "HS";
    case SPEED_SUPER: return "SS 5 Gb/s";
    default: return "SS+ 10 Gb/s";
  }
}

static uint16_t default_mps(uint8_t speed) {
  switch (speed) {
    case SPEED_HIGH: return 64;
    case SPEED_FULL:
    case SPEED_LOW: return 8;
    default: return 512;
  }
}

static uint32_t interval_for(uint8_t speed, uint8_t b_interval) {
  if (speed == SPEED_HIGH || is_super(speed)) {
    uint32_t v = b_interval == 0 ? 0 : (uint32_t)b_interval - 1U;
    return v > 15 ? 15 : v;
  }
  uint32_t frames = b_interval == 0 ? 1 : b_interval;
  uint32_t micro = frames * 8U;
  uint32_t v = 0;
  while ((1U << (v + 1)) <= micro && v < 10) v++;
  return v < 3 ? 3 : v;
}

static bool root_port_reset(struct xhci *hc, unsigned port) {
  uint32_t off = 0x400 + 0x10 * (port - 1);
  uint32_t sc = rd32(hc->op, off);
  if (!(sc & PORTSC_CCS)) return false;
  if (!(sc & PORTSC_PED)) {
    wr32(hc->op, off, (sc & PORTSC_PP) | PORTSC_PR);
    for (int i = 0; i < 100; i++) {
      usb_delay_ms(2);
      sc = rd32(hc->op, off);
      if (sc & PORTSC_PRC) break;
    }
    usb_delay_ms(10);
  }
  sc = rd32(hc->op, off);
  wr32(hc->op, off, (sc & PORTSC_PP) | (sc & PORTSC_CHANGES));
  return (rd32(hc->op, off) & PORTSC_PED) != 0;
}

/* Interfaces of a configuration descriptor, alternate setting 0 only. */
static void describe_ifaces(struct usb_info *info, const uint8_t *cfg, uint16_t total) {
  info->iface_count = 0;
  for (uint16_t off = 0; off + 2 <= total && cfg[off] >= 2; off = (uint16_t)(off + cfg[off])) {
    const uint8_t *p = cfg + off;
    if (p[1] != 4 || p[0] < 9 || p[3] != 0 || info->iface_count == USB_INFO_IFACES) continue;
    uint8_t *slot = info->ifaces[info->iface_count++];
    slot[0] = p[5];
    slot[1] = p[6];
    slot[2] = p[7];
  }
}

static bool has_iface_class(const struct usb_info *info, uint8_t cls) {
  for (unsigned i = 0; i < info->iface_count; i++) {
    if (info->ifaces[i][0] == cls) return true;
  }
  return false;
}

size_t usb_list(struct usb_info *out, size_t max) {
  size_t n = 0;
  for (int i = 0; i < MAX_USB_DEVS && n < max; i++) {
    if (g_devs[i].active) out[n++] = g_devs[i].info;
  }
  return n;
}

static struct usb_dev *alloc_dev(void) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (!g_devs[i].active && g_devs[i].hc == NULL) {
      memset(&g_devs[i], 0, sizeof(g_devs[i]));
      return &g_devs[i];
    }
  }
  return NULL;
}

static void free_dev(struct usb_dev *d) {
  ring_free(&d->ep0);
  for (int i = 0; i < MAX_HID_IFACES; i++) {
    ring_free(&d->eps[i].ring);
    if (d->eps[i].buf_phys) pmm_free_page(d->eps[i].buf_phys);
  }
  ring_free(&d->msc.in.ring);
  ring_free(&d->msc.out.ring);
  for (unsigned i = 0; i < USBFN_EPS; i++) ring_free(&d->fn_eps[i].ring);
  if (d->msc.io_phys) pmm_free_page(d->msc.io_phys);
  if (d->out_ctx) pmm_free_page(d->out_ctx);
  if (d->in_ctx) pmm_free_page(d->in_ctx);
  memset(d, 0, sizeof(*d));
}

static void detach(struct usb_dev *d) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (g_devs[i].active && g_devs[i].parent == d) detach(&g_devs[i]);
  }
  struct xhci *hc = d->hc;
  d->active = false;
  if (d->msc.active) {
    d->msc.active = false;
    blk_set_gone(d->msc.blk);
  }
  if (d->fn != NULL) {
    const struct usbfn_driver *fn = d->fn;
    d->fn = NULL;
    fn->gone(d->fn_ctx);
  }
  if (d->slot) {
    hc->dcbaa[d->slot] = 0;
    command(hc, 0, 0, (TRB_DISABLE_SLOT << 10) | ((uint32_t)d->slot << 24), NULL);
  }
  kprintf("[usb] %s port %u%s: odłączono\n", d->hub ? "hub" : "urządzenie", d->depth ? d->parent_port : d->port,
          d->depth ? " (hub)" : "");
  free_dev(d);
}

static void fill_slot_ctx(struct usb_dev *d, volatile uint32_t *sl, uint32_t entries) {
  sl[0] = (entries << 27) | ((uint32_t)d->speed << 20) | (d->route & 0xFFFFF);
  if (d->hub) {
    sl[0] |= 1U << 26;
  }
  sl[1] = ((uint32_t)d->port << 16) | (d->hub ? (uint32_t)d->hub_ports << 24 : 0);
  sl[2] = (uint32_t)d->tt_slot | ((uint32_t)d->tt_port << 8);
  sl[3] = 0;
}

static int address_device(struct usb_dev *d) {
  struct xhci *hc = d->hc;
  uint8_t slot;
  if (command(hc, 0, 0, TRB_ENABLE_SLOT << 10, &slot) != 0 || slot == 0) return -1;
  d->slot = slot;
  if (!alloc_dma(&d->out_ctx, 1) || !alloc_dma(&d->in_ctx, 1) || !ring_init(&d->ep0)) return -1;
  hc->dcbaa[slot] = d->out_ctx;

  volatile uint32_t *icc = ctx_at(hc, d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(hc, d->in_ctx, 1);
  volatile uint32_t *ep0 = ctx_at(hc, d->in_ctx, 2);
  icc[1] = (1U << 0) | (1U << 1);
  fill_slot_ctx(d, sl, 1);
  ep0[1] = (3U << 1) | (4U << 3) | ((uint32_t)default_mps(d->speed) << 16);
  ep0[2] = (uint32_t)d->ep0.phys | 1U;
  ep0[3] = (uint32_t)(d->ep0.phys >> 32);
  ep0[4] = 8;
  return command(hc, d->in_ctx, 0, (TRB_ADDRESS_DEVICE << 10) | ((uint32_t)slot << 24), NULL);
}

static int fix_mps0(struct usb_dev *d, uint16_t mps) {
  if (is_super(d->speed)) mps = mps < 16 ? (uint16_t)(1U << mps) : 512;
  if (mps == 0 || mps == default_mps(d->speed)) return 0;
  volatile uint32_t *icc = ctx_at(d->hc, d->in_ctx, 0);
  volatile uint32_t *ep0 = ctx_at(d->hc, d->in_ctx, 2);
  icc[0] = 0;
  icc[1] = 1U << 1;
  ep0[1] = (ep0[1] & 0xFFFF) | ((uint32_t)mps << 16);
  return command(d->hc, d->in_ctx, 0, (TRB_EVALUATE_CTX << 10) | ((uint32_t)d->slot << 24), NULL);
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

static unsigned find_hids(const uint8_t *cfg, uint16_t total, struct hid_iface *out, unsigned max) {
  struct hid_iface cur = {0};
  bool in_hid = false;
  unsigned n = 0;
  for (uint16_t off = 0; off + 2 <= total && cfg[off] >= 2 && n < max; off += cfg[off]) {
    const uint8_t *p = cfg + off;
    if (p[1] == 4 && cfg[off] >= 9) {
      if (in_hid && cur.ep_addr) out[n++] = cur;
      in_hid = p[5] == 3 && p[3] == 0; /* HID, alternate setting 0 */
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
  if (in_hid && cur.ep_addr && n < max) out[n++] = cur;
  return n;
}

static int configure_endpoints(struct usb_dev *d, const struct hid_iface *h, unsigned count) {
  struct xhci *hc = d->hc;
  volatile uint32_t *icc = ctx_at(hc, d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(hc, d->in_ctx, 1);
  icc[0] = 0;
  icc[1] = 1U << 0;
  uint32_t max_dci = 1;
  for (unsigned i = 0; i < count; i++) {
    struct hid_ep *e = &d->eps[i];
    e->dci = (uint8_t)((h[i].ep_addr & 0x0F) * 2 + 1);
    e->mps = h[i].ep_mps > REPORT_BUF ? REPORT_BUF : h[i].ep_mps;
    if (!ring_init(&e->ring)) return -1;
    volatile uint32_t *ep = ctx_at(hc, d->in_ctx, 1 + e->dci);
    for (int w = 0; w < 8; w++) ep[w] = 0;
    ep[0] = interval_for(d->speed, h[i].ep_interval) << 16;
    ep[1] = (3U << 1) | (7U << 3) | ((uint32_t)h[i].ep_mps << 16);
    ep[2] = (uint32_t)e->ring.phys | 1U;
    ep[3] = (uint32_t)(e->ring.phys >> 32);
    ep[4] = ((uint32_t)h[i].ep_mps << 16) | h[i].ep_mps;
    icc[1] |= 1U << e->dci;
    if (e->dci > max_dci) max_dci = e->dci;
  }
  fill_slot_ctx(d, sl, max_dci);
  return command(hc, d->in_ctx, 0, (TRB_CONFIGURE_EP << 10) | ((uint32_t)d->slot << 24), NULL);
}

static bool setup_hid(struct usb_dev *d, const uint8_t *cfg, uint16_t total, uint8_t config_value, uint16_t vid,
                      uint16_t pid) {
  struct hid_iface h[MAX_HID_IFACES];
  unsigned n = find_hids(cfg, total, h, MAX_HID_IFACES);
  if (n == 0) {
    kprintf("[usb] %04x:%04x: nie HID, pominięto\n", vid, pid);
    return false;
  }
  if (control(d, 0x00, 9, config_value, 0, 0, 0) != 0) return false;

  unsigned ok = 0;
  struct hid_iface use[MAX_HID_IFACES];
  for (unsigned i = 0; i < n; i++) {
    struct hid_ep *e = &d->eps[ok];
    bool keyboard = h[i].subclass == 1 && h[i].protocol == 1;
    if (keyboard) {
      control(d, 0x21, 0x0B, 0, h[i].number, 0, 0); /* SET_PROTOCOL boot */
      control(d, 0x21, 0x0A, 0, h[i].number, 0, 0); /* SET_IDLE */
      hid_init_keyboard(&e->hid);
    } else {
      uint16_t len = h[i].report_len ? h[i].report_len : 256;
      if (len > 4096) len = 4096;
      uint8_t *scratch = d->hc->scratch;
      if (control(d, 0x81, 6, 0x2200, h[i].number, d->hc->scratch_phys, len) != 0) {
        kprintf("[usb] %04x:%04x: interfejs %u: nie można odczytać deskryptora raportów\n", vid, pid, h[i].number);
        continue;
      }
      if (!hid_init_pointer(&e->hid, scratch, len)) {
        kprintf("[usb] %04x:%04x: interfejs %u: brak osi X/Y (%u B deskryptora), pominięto\n", vid, pid, h[i].number, len);
        continue;
      }
    }
    use[ok++] = h[i];
    char layout[96];
    hid_describe(&e->hid, layout, sizeof(layout));
    kprintf("[usb] %04x:%04x: interfejs %u, %s: %s\n", vid, pid, h[i].number, speed_name(d->speed), layout);
  }
  if (ok == 0) {
    kprintf("[usb] %04x:%04x: nieobsługiwany układ raportów HID\n", vid, pid);
    return false;
  }
  if (configure_endpoints(d, use, ok) != 0) return false;
  for (unsigned i = 0; i < ok; i++) {
    struct hid_ep *e = &d->eps[i];
    e->buf = alloc_dma(&e->buf_phys, 1);
    if (e->buf == NULL) return false;
    e->active = true;
  }
  return true;
}

static bool setup_hub(struct usb_dev *d, uint8_t config_value, uint8_t protocol, uint16_t vid, uint16_t pid) {
  bool super = is_super(d->speed);
  if (d->depth >= 5) return false;
  if (control(d, 0x00, 9, config_value, 0, 0, 0) != 0) return false;
  uint8_t *desc = d->hc->scratch;
  /* USB 2.0 hub descriptor 0x29, SuperSpeed hub descriptor 0x2A */
  if (control(d, 0xA0, 6, super ? 0x2A00 : 0x2900, 0, d->hc->scratch_phys, super ? 12 : 9) != 0) return false;
  d->hub_ports = desc[2];
  uint16_t chars = (uint16_t)(desc[3] | (desc[4] << 8));
  unsigned power_ms = desc[5] * 2U;
  if (d->hub_ports == 0 || d->hub_ports > 15) return false;
  d->hub = true;

  /* Tell the controller this slot is a hub (needed for split transactions
     and for SuperSpeed route strings). */
  volatile uint32_t *icc = ctx_at(d->hc, d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(d->hc, d->in_ctx, 1);
  icc[0] = 0;
  icc[1] = 1U << 0;
  fill_slot_ctx(d, sl, 1);
  if (!super) {
    if (d->speed == SPEED_HIGH && protocol == 2) sl[0] |= 1U << 25; /* multi TT */
    sl[2] |= ((uint32_t)(chars >> 5) & 3U) << 16;                    /* TT think time */
  }
  if (command(d->hc, d->in_ctx, 0, (TRB_CONFIGURE_EP << 10) | ((uint32_t)d->slot << 24), NULL) != 0) {
    kprintf("[usb] hub %04x:%04x: konfiguracja slotu nieudana\n", vid, pid);
    return false;
  }
  /* SET_HUB_DEPTH: a SuperSpeed hub needs its tier to parse route strings. */
  if (super && control(d, 0x20, 12, d->depth, 0, 0, 0) != 0) {
    kprintf("[usb] hub %04x:%04x: SET_HUB_DEPTH nieudane\n", vid, pid);
  }
  for (unsigned p = 1; p <= d->hub_ports; p++) control(d, 0x23, 3, FEAT_PORT_POWER, (uint16_t)p, 0, 0);
  usb_delay_ms(power_ms < 100 ? 100 : power_ms);
  d->hub_next_poll = 0;
  kprintf("[usb] hub %04x:%04x: %u portów (%s)\n", vid, pid, d->hub_ports, super ? "USB 3" : "USB 2");
  return true;
}

/* ----------------------------------------------------- mass storage */

#define MSC_BUF 512

static void msc_model(struct msc *m, const uint8_t *inq) {
  size_t n = 0;
  for (int i = 8; i < 36 && n + 1 < sizeof(m->model); i++) {
    char c = (char)inq[i];
    if (c < 0x20 || c > 0x7E) c = ' ';
    if (c == ' ' && (n == 0 || m->model[n - 1] == ' ')) continue;
    m->model[n++] = c;
  }
  while (n > 0 && m->model[n - 1] == ' ') n--;
  m->model[n] = 0;
  if (n == 0) memcpy(m->model, "USB", 4);
}

static bool find_msc(const uint8_t *cfg, uint16_t total, struct msc *m) {
  bool in_msc = false;
  bool found = false;
  struct bulk_ep *last = NULL;
  for (uint16_t off = 0; off + 2 <= total && cfg[off] >= 2; off += cfg[off]) {
    const uint8_t *p = cfg + off;
    if (p[1] == 4 && cfg[off] >= 9) {
      if (found) break;
      /* class 8, SCSI transparent (6) or SFF-8070i (5) / ATAPI (2), BOT 0x50 */
      in_msc = p[5] == 8 && (p[6] == 6 || p[6] == 5 || p[6] == 2) && p[7] == 0x50 && p[3] == 0;
      if (in_msc) {
        memset(&m->in, 0, sizeof(m->in));
        memset(&m->out, 0, sizeof(m->out));
        m->iface = p[2];
      }
      last = NULL;
    } else if (p[1] == 5 && in_msc && cfg[off] >= 7 && (p[3] & 3) == 2) {
      struct bulk_ep *e = (p[2] & 0x80) ? &m->in : &m->out;
      e->addr = p[2];
      e->mps = (uint16_t)((p[4] | (p[5] << 8)) & 0x7FF);
      last = e;
      found = m->in.addr && m->out.addr;
    } else if (p[1] == 0x30 && in_msc && last != NULL && cfg[off] >= 6) {
      last->burst = p[2]; /* SuperSpeed endpoint companion */
    }
  }
  return m->in.addr && m->out.addr;
}

static bool configure_bulk(struct usb_dev *d) {
  struct xhci *hc = d->hc;
  struct msc *m = &d->msc;
  volatile uint32_t *icc = ctx_at(hc, d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(hc, d->in_ctx, 1);
  icc[0] = 0;
  icc[1] = 1U << 0;
  uint32_t max_dci = 1;
  struct bulk_ep *eps[2] = {&m->out, &m->in};
  for (int i = 0; i < 2; i++) {
    struct bulk_ep *e = eps[i];
    bool in = (e->addr & 0x80) != 0;
    e->dci = (uint8_t)((e->addr & 0x0F) * 2 + (in ? 1 : 0));
    if (!ring_init(&e->ring)) return false;
    volatile uint32_t *ep = ctx_at(hc, d->in_ctx, 1 + e->dci);
    for (int w = 0; w < 8; w++) ep[w] = 0;
    ep[1] = (3U << 1) | ((in ? 6U : 2U) << 3) | ((uint32_t)e->burst << 8) | ((uint32_t)e->mps << 16);
    ep[2] = (uint32_t)e->ring.phys | 1U;
    ep[3] = (uint32_t)(e->ring.phys >> 32);
    ep[4] = 3072;
    icc[1] |= 1U << e->dci;
    if (e->dci > max_dci) max_dci = e->dci;
  }
  fill_slot_ctx(d, sl, max_dci);
  return command(hc, d->in_ctx, 0, (TRB_CONFIGURE_EP << 10) | ((uint32_t)d->slot << 24), NULL) == 0;
}

/* Waits for the transfer event of the single TD outstanding on (slot, dci). */
static bool wait_transfer(struct xhci *hc, uint8_t slot, uint8_t dci, uint64_t timeout_ms, struct trb *out) {
  uint64_t start = tsc_ns();
  for (uint64_t spins = 0;; spins++) {
    struct trb ev;
    if (!ev_next(hc, &ev)) {
      if (tsc_hz() ? tsc_ns() - start > timeout_ms * 1000000ULL : spins > timeout_ms * 2000ULL) return false;
      udelay(1);
      continue;
    }
    uint32_t t = (ev.control >> 10) & 0x3F;
    if (t == TRB_TRANSFER_EVENT && (ev.control >> 24) == slot && ((ev.control >> 16) & 0x1F) == dci) {
      *out = ev;
      return true;
    }
    dispatch_async(hc, &ev);
  }
}

/* Clears a halted bulk endpoint: Reset Endpoint, move the dequeue pointer
   past the failed TD, CLEAR_FEATURE(ENDPOINT_HALT) on the device. */
static void bulk_unstall(struct usb_dev *d, struct bulk_ep *e) {
  struct xhci *hc = d->hc;
  uint32_t ids = ((uint32_t)d->slot << 24) | ((uint32_t)e->dci << 16);
  command(hc, 0, 0, (TRB_RESET_EP << 10) | ids, NULL);
  uint64_t deq = e->ring.phys + (uint64_t)e->ring.enq * sizeof(struct trb);
  command(hc, deq | e->ring.cycle, 0, (TRB_SET_TR_DEQ << 10) | ids, NULL);
  control(d, 0x02, 1, 0, e->addr, 0, 0);
}

/* 0 ok, -CC_STALL on a stall, other negatives on errors; *actual = bytes moved */
static int bulk(struct usb_dev *d, struct bulk_ep *e, uint64_t phys, uint32_t len, uint32_t *actual) {
  *actual = 0;
  uint32_t left = len;
  uint32_t packets_total = (len + e->mps - 1) / e->mps;
  uint32_t sent = 0;
  do {
    uint32_t chunk = 0x10000U - (uint32_t)(phys & 0xFFFFU);
    if (chunk > left) chunk = left;
    left -= chunk;
    uint32_t done_packets = (sent + chunk) / e->mps;
    uint32_t td_size = left == 0 ? 0 : packets_total - done_packets;
    if (td_size > 31) td_size = 31;
    /* ISP only on the last TRB: one event per TD, even for short packets. */
    uint32_t ctl = (TRB_NORMAL << 10) | (left ? TRB_CHAIN : (TRB_IOC | TRB_ISP));
    ring_push(&e->ring, phys, chunk | (td_size << 17), ctl);
    phys += chunk;
    sent += chunk;
  } while (left > 0);
  d->hc->db[d->slot] = e->dci;
  struct trb ev;
  if (!wait_transfer(d->hc, d->slot, e->dci, 10000, &ev)) return -1;
  uint32_t cc = ev.status >> 24;
  if (cc == CC_SUCCESS || cc == CC_SHORT_PACKET) {
    uint32_t residue = ev.status & 0xFFFFFF;
    *actual = residue > len ? 0 : len - residue;
    return 0;
  }
  return -(int)cc;
}

/* ------------------------------------------------- function drivers */

static uint64_t g_bounce_phys;
static uint8_t *g_bounce;

void *usbfn_alloc(uint64_t *phys, unsigned pages) { return alloc_dma(phys, pages); }

void usbfn_free(uint64_t phys, unsigned pages) {
  if (phys) pmm_free_pages(phys, pages);
}

int usbfn_control(struct usb_dev *d, uint8_t type, uint8_t request, uint16_t value, uint16_t index, void *data,
                  uint16_t len) {
  if (len > 4096) return -1;
  if (g_bounce == NULL && (g_bounce = alloc_dma(&g_bounce_phys, 1)) == NULL) return -1;
  bool in = (type & 0x80) != 0;
  if (!in && len) memcpy(g_bounce, data, len);
  if (in) memset(g_bounce, 0, len);
  int rc = control(d, type, request, value, index, g_bounce_phys, len);
  if (rc != 0) return rc;
  if (in && len) memcpy(data, g_bounce, len);
  return len;
}

bool usbfn_set_config(struct usb_dev *d, uint8_t value) { return control(d, 0x00, 9, value, 0, 0, 0) == 0; }

int usbfn_string(struct usb_dev *d, uint8_t index, char *out, unsigned cap) {
  uint8_t raw[255];
  if (index == 0 || cap == 0 || usbfn_control(d, 0x80, 6, (uint16_t)(0x0300 | index), 0x0409, raw, sizeof(raw)) < 0) return -1;
  unsigned chars = raw[0] >= 2 ? (raw[0] - 2U) / 2U : 0;
  unsigned n = 0;
  for (unsigned i = 0; i < chars && n + 1 < cap; i++) {
    uint8_t lo = raw[2 + 2 * i], hi = raw[3 + 2 * i];
    out[n++] = (hi == 0 && lo >= 0x20 && lo < 0x7F) ? (char)lo : '?';
  }
  out[n] = 0;
  return (int)n;
}

uint16_t usbfn_mps(struct usb_dev *d, unsigned ep) { return ep < d->fn_count ? d->fn_eps[ep].mps : 0; }

bool usbfn_bind(struct usb_dev *d, const struct usbfn_driver *drv, void *ctx, const struct usbfn_ep *eps,
                unsigned count) {
  if (count > USBFN_EPS) return false;
  struct xhci *hc = d->hc;
  volatile uint32_t *icc = ctx_at(hc, d->in_ctx, 0);
  volatile uint32_t *sl = ctx_at(hc, d->in_ctx, 1);
  icc[0] = 0;
  icc[1] = 1U << 0;
  uint32_t max_dci = 1;
  for (unsigned i = 0; i < count; i++) {
    struct fn_ep *e = &d->fn_eps[i];
    bool in = (eps[i].addr & 0x80) != 0;
    bool intr = eps[i].type == USBFN_INTERRUPT;
    memset(e, 0, sizeof(*e));
    e->dci = (uint8_t)((eps[i].addr & 0x0F) * 2 + (in ? 1 : 0));
    e->mps = eps[i].mps;
    if (!ring_init(&e->ring)) return false;
    volatile uint32_t *ep = ctx_at(hc, d->in_ctx, 1 + e->dci);
    for (int w = 0; w < 8; w++) ep[w] = 0;
    uint32_t ep_type = intr ? (in ? 7U : 3U) : (in ? 6U : 2U);
    if (intr) ep[0] = interval_for(d->speed, eps[i].interval) << 16;
    ep[1] = (3U << 1) | (ep_type << 3) | ((uint32_t)e->mps << 16);
    ep[2] = (uint32_t)e->ring.phys | 1U;
    ep[3] = (uint32_t)(e->ring.phys >> 32);
    ep[4] = intr ? (((uint32_t)e->mps << 16) | e->mps) : 3072;
    icc[1] |= 1U << e->dci;
    if (e->dci > max_dci) max_dci = e->dci;
  }
  fill_slot_ctx(d, sl, max_dci);
  if (command(hc, d->in_ctx, 0, (TRB_CONFIGURE_EP << 10) | ((uint32_t)d->slot << 24), NULL) != 0) return false;
  d->fn_count = count;
  d->fn = drv;
  d->info.driver = drv->kind;
  d->fn_ctx = ctx;
  return true;
}

bool usbfn_submit(struct usb_dev *d, unsigned ep, uint64_t phys, uint32_t len, uint64_t tag) {
  if (d->fn == NULL || ep >= d->fn_count) return false;
  struct fn_ep *e = &d->fn_eps[ep];
  if (e->count == USBFN_QUEUE || e->halted || len == 0 || len > 0x10000 - (phys & 0xFFFF)) return false;
  unsigned at = (e->head + e->count) % USBFN_QUEUE;
  e->lens[at] = len;
  e->tags[at] = tag;
  e->count++;
  ring_push(&e->ring, phys, len, (TRB_NORMAL << 10) | TRB_IOC | TRB_ISP);
  d->hc->db[d->slot] = e->dci;
  return true;
}

/* Resets halted endpoints and fails the transfers that were queued on them,
   so the driver can queue its buffers again. Runs in the USB thread. */
static void fn_recover(struct usb_dev *d) {
  d->fn_halted = false;
  for (unsigned i = 0; i < d->fn_count && d->fn != NULL; i++) {
    struct fn_ep *e = &d->fn_eps[i];
    if (!e->halted) continue;
    uint32_t ids = ((uint32_t)d->slot << 24) | ((uint32_t)e->dci << 16);
    command(d->hc, 0, 0, (TRB_RESET_EP << 10) | ids, NULL);
    uint64_t deq = e->ring.phys + (uint64_t)e->ring.enq * sizeof(struct trb);
    command(d->hc, deq | e->ring.cycle, 0, (TRB_SET_TR_DEQ << 10) | ids, NULL);
    e->halted = false;
    while (e->count > 0 && d->fn != NULL) {
      uint64_t tag = e->tags[e->head];
      e->head = (uint8_t)((e->head + 1) % USBFN_QUEUE);
      e->count--;
      d->fn->complete(d->fn_ctx, i, tag, -1, 0);
    }
  }
}

static void fn_recover_all(void) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    if (g_devs[i].active && g_devs[i].fn != NULL && g_devs[i].fn_halted) fn_recover(&g_devs[i]);
  }
}

unsigned usbfn_interfaces(const uint8_t *cfg, uint16_t total, struct usbfn_iface *out, unsigned max) {
  unsigned n = 0;
  struct usbfn_iface *cur = NULL;
  for (uint16_t off = 0; off + 2 <= total && cfg[off] >= 2 && off + cfg[off] <= total; off = (uint16_t)(off + cfg[off])) {
    const uint8_t *p = cfg + off;
    if (p[1] == 4 && p[0] >= 9) {
      cur = n < max ? &out[n++] : NULL;
      if (cur == NULL) break;
      memset(cur, 0, sizeof(*cur));
      cur->number = p[2];
      cur->alt = p[3];
      cur->cls = p[5];
      cur->subclass = p[6];
      cur->protocol = p[7];
      cur->extra = p + p[0];
    } else if (p[1] == 5 && p[0] >= 7 && cur != NULL) {
      if (cur->ep_count < 3) {
        struct usbfn_ep *e = &cur->eps[cur->ep_count++];
        e->addr = p[2];
        e->type = p[3] & 3;
        e->mps = (uint16_t)((p[4] | (p[5] << 8)) & 0x7FF);
        e->interval = p[6];
      }
    } else if (cur != NULL && cur->ep_count == 0) {
      cur->extra_len = (uint16_t)(p + p[0] - cur->extra);
    }
  }
  return n;
}

static const struct usbfn_driver *const g_fn_drivers[] = {&usbnet_driver, &btusb_driver};

/* Offers a device to the function drivers with all its configurations. */
static bool probe_functions(struct usb_dev *d, const uint8_t *cfg0, uint16_t total0, uint8_t configs) {
  static uint8_t cfg[USBFN_CONFIGS][4096];
  struct usbfn_configs all = {0};
  memcpy(cfg[0], cfg0, total0);
  all.desc[all.count] = cfg[0];
  all.len[all.count++] = total0;
  for (uint8_t i = 1; i < configs && all.count < USBFN_CONFIGS; i++) {
    uint8_t head[9];
    if (usbfn_control(d, 0x80, 6, (uint16_t)(0x0200 | i), 0, head, 9) < 0) break;
    uint16_t total = (uint16_t)(head[2] | (head[3] << 8));
    if (total > 4096) total = 4096;
    if (usbfn_control(d, 0x80, 6, (uint16_t)(0x0200 | i), 0, cfg[all.count], total) < 0) break;
    all.desc[all.count] = cfg[all.count];
    all.len[all.count++] = total;
  }
  for (unsigned i = 0; i < sizeof(g_fn_drivers) / sizeof(g_fn_drivers[0]); i++) {
    if (g_fn_drivers[i]->probe(d, &d->info, &all)) return true;
    /* a driver that gave up after binding leaves its endpoints behind */
    for (unsigned e = 0; e < USBFN_EPS; e++) ring_free(&d->fn_eps[e].ring);
    d->fn = NULL;
    d->fn_ctx = NULL;
    d->fn_count = 0;
    d->info.driver = USB_DRIVER_NONE;
  }
  return false;
}

static void msc_reset_recovery(struct usb_dev *d) {
  struct msc *m = &d->msc;
  control(d, 0x21, 0xFF, 0, m->iface, 0, 0);
  bulk_unstall(d, &m->in);
  bulk_unstall(d, &m->out);
}

/* One SCSI command over BOT. 0 = good, 1 = check condition, <0 = failure. */
static int scsi(struct usb_dev *d, const uint8_t *cdb, uint8_t cdb_len, bool in, uint64_t phys, uint32_t len) {
  struct msc *m = &d->msc;
  uint8_t *cbw = m->io;
  memset(cbw, 0, 31);
  uint32_t tag = ++m->tag;
  cbw[0] = 'U'; cbw[1] = 'S'; cbw[2] = 'B'; cbw[3] = 'C';
  memcpy(cbw + 4, &tag, 4);
  memcpy(cbw + 8, &len, 4);
  cbw[12] = in ? 0x80 : 0;
  cbw[13] = m->lun;
  cbw[14] = cdb_len;
  memcpy(cbw + 15, cdb, cdb_len);
  uint32_t actual;
  int rc = bulk(d, &m->out, m->io_phys, 31, &actual);
  if (rc != 0) {
    msc_reset_recovery(d);
    return -1;
  }
  if (len > 0) {
    rc = bulk(d, in ? &m->in : &m->out, phys, len, &actual);
    if (rc == -CC_STALL) {
      bulk_unstall(d, in ? &m->in : &m->out);
    } else if (rc != 0) {
      msc_reset_recovery(d);
      return -1;
    }
  }
  uint8_t *csw = m->io + 64;
  for (int attempt = 0; attempt < 2; attempt++) {
    rc = bulk(d, &m->in, m->io_phys + 64, 13, &actual);
    if (rc == -CC_STALL) {
      bulk_unstall(d, &m->in);
      continue;
    }
    break;
  }
  uint32_t sig, csw_tag;
  memcpy(&sig, csw, 4);
  memcpy(&csw_tag, csw + 4, 4);
  if (rc != 0 || actual < 13 || sig != 0x53425355U || csw_tag != tag || csw[12] > 1) {
    msc_reset_recovery(d);
    return -1;
  }
  return csw[12];
}

static int scsi_simple(struct usb_dev *d, const uint8_t *cdb, uint8_t cdb_len, uint32_t len) {
  return scsi(d, cdb, cdb_len, len > 0, d->msc.io_phys + MSC_BUF, len);
}

static int32_t msc_rw(void *ctx, bool write, uint64_t lba, uint32_t count, uint64_t phys) {
  struct usb_dev *d = ctx;
  struct msc *m = &d->msc;
  if (!d->active || !m->active) return -1;
  uint8_t cdb[16] = {0};
  uint8_t len;
  if (lba + count > 0xFFFFFFFFULL || count > 0xFFFF) {
    cdb[0] = write ? 0x8A : 0x88; /* READ/WRITE(16) */
    for (int i = 0; i < 8; i++) cdb[2 + i] = (uint8_t)(lba >> (56 - 8 * i));
    for (int i = 0; i < 4; i++) cdb[10 + i] = (uint8_t)(count >> (24 - 8 * i));
    len = 16;
  } else {
    cdb[0] = write ? 0x2A : 0x28; /* READ/WRITE(10) */
    for (int i = 0; i < 4; i++) cdb[2 + i] = (uint8_t)(lba >> (24 - 8 * i));
    cdb[7] = (uint8_t)(count >> 8);
    cdb[8] = (uint8_t)count;
    len = 10;
  }
  uint32_t bytes = count * m->block_size;
  for (int attempt = 0; attempt < 3; attempt++) {
    int rc = scsi(d, cdb, len, !write, phys, bytes);
    if (rc == 0) return 0;
    if (rc == 1) {
      uint8_t sense[6] = {0x03, 0, 0, 0, 18, 0};
      scsi_simple(d, sense, 6, 18);
    }
  }
  return -1;
}

static int32_t msc_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return msc_rw(ctx, false, lba, count, phys);
}

static int32_t msc_write(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return msc_rw(ctx, true, lba, count, phys);
}

static int32_t msc_flush(void *ctx) {
  struct usb_dev *d = ctx;
  if (!d->active || !d->msc.active) return -1;
  uint8_t cdb[10] = {0x35};
  return scsi_simple(d, cdb, 10, 0) < 0 ? -1 : 0;
}

static const struct blk_ops g_msc_ops = {msc_read, msc_write, msc_flush};

static bool setup_msc(struct usb_dev *d, uint8_t config_value, uint16_t vid, uint16_t pid) {
  struct msc *m = &d->msc;
  if (control(d, 0x00, 9, config_value, 0, 0, 0) != 0) return false;
  if (!configure_bulk(d)) return false;
  m->io = alloc_dma(&m->io_phys, 1);
  if (m->io == NULL) return false;
  m->lun = 0;
  uint8_t *data = m->io + MSC_BUF;

  uint8_t inquiry[6] = {0x12, 0, 0, 0, 36, 0};
  if (scsi_simple(d, inquiry, 6, 36) != 0) {
    kprintf("[usb] %04x:%04x: pamięć masowa nie odpowiada na INQUIRY\n", vid, pid);
    return false;
  }
  msc_model(m, data);
  bool removable = (data[1] & 0x80) != 0;

  /* Wait for the medium: card readers and slow disks need a moment. */
  bool ready = false;
  for (int i = 0; i < 20 && !ready; i++) {
    uint8_t tur[6] = {0};
    int rc = scsi_simple(d, tur, 6, 0);
    if (rc == 0) {
      ready = true;
    } else {
      uint8_t sense[6] = {0x03, 0, 0, 0, 18, 0};
      scsi_simple(d, sense, 6, 18);
      uint8_t key = data[2] & 0x0F, asc = data[12];
      if (key == 0x02 && asc == 0x3A) break; /* medium not present */
      usb_delay_ms(100);
    }
  }
  if (!ready) {
    kprintf("[usb] %04x:%04x: %s - brak nośnika\n", vid, pid, m->model);
    m->active = false;
    return true; /* keep the device configured, just no disk */
  }

  uint8_t cap10[10] = {0x25};
  if (scsi_simple(d, cap10, 10, 8) != 0) return false;
  uint32_t last = ((uint32_t)data[0] << 24) | ((uint32_t)data[1] << 16) | ((uint32_t)data[2] << 8) | data[3];
  uint32_t bsize = ((uint32_t)data[4] << 24) | ((uint32_t)data[5] << 16) | ((uint32_t)data[6] << 8) | data[7];
  uint64_t blocks = (uint64_t)last + 1;
  if (last == 0xFFFFFFFFU) {
    uint8_t cap16[16] = {0x9E, 0x10};
    cap16[13] = 32;
    if (scsi_simple(d, cap16, 16, 32) != 0) return false;
    uint64_t l = 0;
    for (int i = 0; i < 8; i++) l = (l << 8) | data[i];
    blocks = l + 1;
    bsize = ((uint32_t)data[8] << 24) | ((uint32_t)data[9] << 16) | ((uint32_t)data[10] << 8) | data[11];
  }
  if (bsize < 512 || bsize > 65536 || (bsize & (bsize - 1)) != 0) {
    kprintf("[usb] %04x:%04x: nieobsługiwany rozmiar bloku %u\n", vid, pid, bsize);
    return false;
  }
  m->block_size = bsize;
  m->blocks = blocks;
  uint32_t max_blocks = 65536U / bsize;
  if (max_blocks == 0) max_blocks = 1;
  m->active = true;
  m->blk = blk_register(BLK_USB, m->model, bsize, blocks, max_blocks, removable ? BLK_F_REMOVABLE : 0, &g_msc_ops, d);
  if (m->blk < 0) {
    m->active = false;
    return false;
  }
  kprintf("[usb] %04x:%04x: pamięć masowa %s (%s)\n", vid, pid, m->model, speed_name(d->speed));
  return true;
}

static struct usb_dev *attach(struct xhci *hc, uint8_t root_port, uint8_t speed, struct usb_dev *parent,
                              uint8_t parent_port) {
  struct usb_dev *d = alloc_dev();
  if (d == NULL) return NULL;
  d->hc = hc;
  d->port = root_port;
  d->speed = speed;
  d->parent = parent;
  d->parent_port = parent_port;
  if (parent != NULL) {
    d->depth = (uint8_t)(parent->depth + 1);
    unsigned shift = 4U * parent->depth;
    d->route = parent->route | ((uint32_t)(parent_port > 15 ? 15 : parent_port) << shift);
    if (speed == SPEED_LOW || speed == SPEED_FULL) {
      if (parent->speed == SPEED_HIGH) {
        d->tt_slot = parent->slot;
        d->tt_port = parent_port;
      } else {
        d->tt_slot = parent->tt_slot;
        d->tt_port = parent->tt_port;
      }
    }
  }

  uint8_t *scratch = hc->scratch;
  uint64_t sp = hc->scratch_phys;
  bool ok = false;
  if (address_device(d) == 0 && control(d, 0x80, 6, 0x0100, 0, sp, 8) == 0 && fix_mps0(d, scratch[7]) == 0 &&
      control(d, 0x80, 6, 0x0100, 0, sp, 18) == 0) {
    uint8_t dev_class = scratch[4];
    uint8_t protocol = scratch[6];
    uint16_t vid = (uint16_t)(scratch[8] | (scratch[9] << 8));
    uint16_t pid = (uint16_t)(scratch[10] | (scratch[11] << 8));
    uint8_t configs = scratch[17];
    d->info = (struct usb_info){.vendor = vid, .product = pid, .dev_class = dev_class, .subclass = scratch[5],
                                .protocol = protocol, .speed = speed, .port = d->depth ? parent_port : root_port,
                                .depth = d->depth};
    if (control(d, 0x80, 6, 0x0200, 0, sp, 9) == 0) {
      uint16_t total = (uint16_t)(scratch[2] | (scratch[3] << 8));
      if (total > 4096) total = 4096;
      if (control(d, 0x80, 6, 0x0200, 0, sp, total) == 0) {
        uint8_t config_value = scratch[5];
        describe_ifaces(&d->info, scratch, total);
        if (dev_class == 9) {
          ok = setup_hub(d, config_value, protocol, vid, pid);
          d->info.driver = USB_DRIVER_HUB;
        } else if (dev_class == 0 && find_msc(scratch, total, &d->msc)) {
          ok = setup_msc(d, config_value, vid, pid);
          d->info.driver = USB_DRIVER_STORAGE;
        } else if (probe_functions(d, scratch, total, configs)) {
          ok = true;
        } else if (has_iface_class(&d->info, 3)) {
          /* setup_hid() reuses the scratch page for report descriptors */
          static uint8_t cfg[4096];
          memcpy(cfg, scratch, total);
          ok = setup_hid(d, cfg, total, config_value, vid, pid);
          d->info.driver = USB_DRIVER_HID;
        } else {
          /* No driver for it yet; it stays listed until it is unplugged. */
          kprintf("[usb] %04x:%04x klasa %02x: brak sterownika\n", vid, pid, dev_class);
          d->info.driver = USB_DRIVER_NONE;
          ok = true;
        }
      }
    }
  }
  if (!ok) {
    if (d->slot) {
      hc->dcbaa[d->slot] = 0;
      command(hc, 0, 0, (TRB_DISABLE_SLOT << 10) | ((uint32_t)d->slot << 24), NULL);
    }
    free_dev(d);
    /* keep the slot of the table marked as used by nothing */
    return NULL;
  }
  d->active = true;
  for (int i = 0; i < MAX_HID_IFACES; i++) {
    if (d->eps[i].active) queue_report(d, &d->eps[i]);
  }
  return d;
}

/* -------------------------------------------------------- root ports */

static struct usb_dev *child_at(struct xhci *hc, struct usb_dev *parent, uint8_t port) {
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    struct usb_dev *d = &g_devs[i];
    if (!d->active || d->hc != hc || d->parent != parent) continue;
    if (parent == NULL ? d->port == port && d->depth == 0 : d->parent_port == port) return d;
  }
  return NULL;
}

static void scan_root_ports(struct xhci *hc) {
  hc->port_dirty = false;
  for (unsigned port = 1; port <= hc->max_ports; port++) {
    uint32_t off = 0x400 + 0x10 * (port - 1);
    uint32_t sc = rd32(hc->op, off);
    struct usb_dev *existing = child_at(hc, NULL, (uint8_t)port);
    if (sc & PORTSC_CHANGES) wr32(hc->op, off, (sc & PORTSC_PP) | (sc & PORTSC_CHANGES));
    if (!(sc & PORTSC_CCS)) {
      if (existing) detach(existing);
      continue;
    }
    if (existing) continue;
    if (!root_port_reset(hc, port)) continue;
    uint8_t speed = (rd32(hc->op, off) >> 10) & 0xF;
    attach(hc, (uint8_t)port, speed, NULL, 0);
  }
}

/* --------------------------------------------------------------- hubs */

static bool hub_status(struct usb_dev *hub, unsigned port, uint16_t *status, uint16_t *change) {
  if (control(hub, 0xA3, 0, 0, (uint16_t)port, hub->hc->scratch_phys, 4) != 0) return false;
  uint8_t *b = hub->hc->scratch;
  *status = (uint16_t)(b[0] | (b[1] << 8));
  *change = (uint16_t)(b[2] | (b[3] << 8));
  return true;
}

static void hub_clear(struct usb_dev *hub, unsigned port, uint16_t feature) {
  control(hub, 0x23, 1, feature, (uint16_t)port, 0, 0);
}

static void hub_port_event(struct usb_dev *hub, unsigned port) {
  bool super = is_super(hub->speed);
  uint16_t status, change;
  if (!hub_status(hub, port, &status, &change)) return;
  if (change & 0x02 && !super) hub_clear(hub, port, FEAT_C_PORT_ENABLE);
  if (change & 0x04 && !super) hub_clear(hub, port, FEAT_C_PORT_SUSPEND);
  if (change & 0x08) hub_clear(hub, port, FEAT_C_PORT_OVER_CURRENT);
  if (change & 0x10) hub_clear(hub, port, FEAT_C_PORT_RESET);
  if (super) {
    if (change & 0x20) hub_clear(hub, port, FEAT_C_BH_PORT_RESET);
    if (change & 0x40) hub_clear(hub, port, FEAT_C_PORT_LINK_STATE);
    if (change & 0x80) hub_clear(hub, port, FEAT_C_PORT_CONFIG_ERROR);
  }
  struct usb_dev *child = child_at(hub->hc, hub, (uint8_t)port);
  if (change & 0x01) {
    hub_clear(hub, port, FEAT_C_PORT_CONNECTION);
    if (child) {
      detach(child);
      child = NULL;
    }
  }
  if (!(status & HUB_PORT_CONNECTION)) {
    if (child) detach(child);
    return;
  }
  if (child) return;

  usb_delay_ms(100); /* debounce */
  /* SuperSpeed links train by themselves; reset only when not enabled. */
  if (!super || !(status & HUB_PORT_ENABLE)) {
    control(hub, 0x23, 3, FEAT_PORT_RESET, (uint16_t)port, 0, 0);
    for (int i = 0; i < 50; i++) {
      usb_delay_ms(10);
      if (!hub_status(hub, port, &status, &change)) return;
      if (!(status & HUB_PORT_RESET) && (change & 0x10)) break;
    }
    hub_clear(hub, port, FEAT_C_PORT_RESET);
    if (super) hub_clear(hub, port, FEAT_C_BH_PORT_RESET);
    usb_delay_ms(10);
  }
  if (!hub_status(hub, port, &status, &change) || !(status & HUB_PORT_ENABLE)) return;
  uint8_t speed;
  if (super) {
    speed = hub->speed;
  } else {
    speed = (status & HUB_PORT_LOW_SPEED) ? SPEED_LOW : (status & HUB_PORT_HIGH_SPEED) ? SPEED_HIGH : SPEED_FULL;
  }
  attach(hub->hc, hub->port, speed, hub, (uint8_t)port);
}

static void poll_hubs(struct xhci *hc) {
  uint64_t now = tsc_ns() / 1000000ULL;
  for (int i = 0; i < MAX_USB_DEVS; i++) {
    struct usb_dev *d = &g_devs[i];
    if (!d->active || d->hc != hc || !d->hub || now < d->hub_next_poll) continue;
    d->hub_next_poll = now + HUB_POLL_MS;
    for (unsigned p = 1; p <= d->hub_ports && d->active; p++) hub_port_event(d, p);
  }
}

/* --------------------------------------------------------- controller */

static void bios_handoff(struct xhci *hc) {
  uint32_t xecp = (rd32(hc->cap, 0x10) >> 16) << 2;
  while (xecp) {
    uint32_t v = rd32(hc->cap, xecp);
    if ((v & 0xFF) == 1) {
      wr32(hc->cap, xecp, v | (1U << 24));
      for (int i = 0; i < 1000 && (rd32(hc->cap, xecp) & (1U << 16)); i++) mdelay(1);
      /* firmware that never lets go: take it anyway */
      wr32(hc->cap, xecp, (rd32(hc->cap, xecp) & ~(1U << 16)) | (1U << 24));
      wr32(hc->cap, xecp + 4, rd32(hc->cap, xecp + 4) & 0xFFFF1FEEU);
      return;
    }
    uint32_t next = (v >> 8) & 0xFF;
    xecp = next ? xecp + (next << 2) : 0;
  }
}

/* Intel PCH (Panther Point .. Lynx Point) power-on routes ports to EHCI:
   switch every switchable port over to xHCI. Newer PCHs ignore this. */
static void intel_port_switch(const pci_dev_t *pdev) {
  if (pdev->vendor != 0x8086) return;
  uint32_t usb3_mask = pci_read32(pdev->bus, pdev->slot, pdev->func, 0xDC);
  uint32_t usb2_mask = pci_read32(pdev->bus, pdev->slot, pdev->func, 0xD4);
  if (usb3_mask == 0xFFFFFFFFU || usb2_mask == 0xFFFFFFFFU) return;
  pci_write32(pdev->bus, pdev->slot, pdev->func, 0xD8, usb3_mask);
  pci_write32(pdev->bus, pdev->slot, pdev->func, 0xD0, usb2_mask);
}

static void xhci_interrupt(void *ctx) {
  struct xhci *hc = ctx;
  wr32(hc->op, 4, USBSTS_EINT);
  wr32(hc->rt, 0x20, rd32(hc->rt, 0x20) | 1U);
  kthread_signal(&g_usb_event);
}

static bool controller_init(struct xhci *hc, const pci_dev_t *pdev) {
  uint64_t bar = pci_bar(pdev, 0);
  pci_enable_bus_master(pdev);
  hc->bus = pdev->bus;
  hc->slot = pdev->slot;
  hc->func = pdev->func;
  hc->cap = vmm_map_mmio(bar, 0x10000);
  if (hc->cap == NULL) return false;
  bios_handoff(hc);
  intel_port_switch(pdev);

  uint32_t caplen = hc->cap[0];
  uint32_t hcs1 = rd32(hc->cap, 4);
  uint32_t hcs2 = rd32(hc->cap, 8);
  uint32_t hcc1 = rd32(hc->cap, 0x10);
  hc->op = hc->cap + caplen;
  hc->rt = hc->cap + (rd32(hc->cap, 0x18) & ~0x1FU);
  hc->db = (volatile uint32_t *)(hc->cap + (rd32(hc->cap, 0x14) & ~0x3U));
  hc->max_slots = hcs1 & 0xFF;
  hc->max_ports = hcs1 >> 24;
  hc->ctx_size = (hcc1 & (1U << 2)) ? 64 : 32;

  wr32(hc->op, 0, rd32(hc->op, 0) & ~1U);
  for (int i = 0; i < 100 && !(rd32(hc->op, 4) & 1U); i++) mdelay(1);
  wr32(hc->op, 0, 1U << 1);
  for (int i = 0; i < 1000 && (rd32(hc->op, 0) & (1U << 1)); i++) mdelay(1);
  for (int i = 0; i < 1000 && (rd32(hc->op, 4) & (1U << 11)); i++) mdelay(1);
  if (rd32(hc->op, 4) & (1U << 11)) return false;

  wr32(hc->op, 0x38, hc->max_slots);
  uint64_t dcbaa_phys;
  hc->dcbaa = alloc_dma(&dcbaa_phys, 1);
  hc->scratch = alloc_dma(&hc->scratch_phys, 1);
  if (hc->dcbaa == NULL || hc->scratch == NULL) return false;

  uint32_t scratch = ((hcs2 >> 27) & 0x1F) | (((hcs2 >> 21) & 0x1F) << 5);
  if (scratch) {
    uint64_t arr_phys;
    volatile uint64_t *arr = alloc_dma(&arr_phys, 1);
    if (arr == NULL) return false;
    for (uint32_t i = 0; i < scratch; i++) arr[i] = pmm_alloc_pages_zeroed(1);
    hc->dcbaa[0] = arr_phys;
  }
  wr64(hc->op, 0x30, dcbaa_phys);

  if (!ring_init(&hc->cmd)) return false;
  wr64(hc->op, 0x18, hc->cmd.phys | 1U);

  uint64_t erst_phys;
  volatile uint64_t *erst = alloc_dma(&erst_phys, 1);
  hc->events = alloc_dma(&hc->events_phys, 1);
  if (erst == NULL || hc->events == NULL) return false;
  erst[0] = hc->events_phys;
  erst[1] = RING_TRBS;
  hc->ev_deq = 0;
  hc->ev_cycle = 1;
  wr32(hc->rt, 0x20 + 0x08, 1);
  wr64(hc->rt, 0x20 + 0x18, hc->events_phys);
  wr64(hc->rt, 0x20 + 0x10, erst_phys);
  wr32(hc->rt, 0x20 + 0x00, rd32(hc->rt, 0x20) | 3U);

  hc->msi = pci_msi_attach(pdev, xhci_interrupt, hc);
  wr32(hc->op, 0, rd32(hc->op, 0) | 1U | (hc->msi ? USBCMD_INTE : 0));
  for (int i = 0; i < 100 && (rd32(hc->op, 4) & 1U); i++) mdelay(1);

  /* Controllers with port power switching start with ports unpowered. */
  bool powered = false;
  for (unsigned port = 1; port <= hc->max_ports; port++) {
    uint32_t off = 0x400 + 0x10 * (port - 1);
    uint32_t sc = rd32(hc->op, off);
    if (!(sc & PORTSC_PP)) {
      wr32(hc->op, off, PORTSC_PP);
      powered = true;
    }
  }
  if (powered) mdelay(20);

  kprintf("[usb] xhci %02x:%02x.%u porty=%u sloty=%u ctx=%u %s\n", pdev->bus, pdev->slot, pdev->func, hc->max_ports,
          hc->max_slots, hc->ctx_size, hc->msi ? "msi" : "polling");
  return true;
}

static bool find_xhci(const pci_dev_t *dev, void *ctx) {
  (void)ctx;
  if (dev->class_code == 0x0C && dev->subclass == 0x03 && dev->prog_if == 0x30) {
    if (g_hc_count >= MAX_HC) return false;
    struct xhci *hc = &g_hcs[g_hc_count];
    memset(hc, 0, sizeof(*hc));
    if (controller_init(hc, dev)) {
      hc->ready = true;
      hc->port_dirty = true;
      g_hc_count++;
    } else {
      kprintf("[usb] xhci %02x:%02x.%u: inicjalizacja nieudana\n", dev->bus, dev->slot, dev->func);
    }
  }
  return true;
}

static bool all_interrupt_driven(void) {
  for (unsigned i = 0; i < g_hc_count; i++) {
    if (!g_hcs[i].msi) return false;
  }
  return true;
}

static bool any_hub(void) {
  for (unsigned i = 0; i < MAX_USB_DEVS; i++) {
    if (g_devs[i].active && g_devs[i].hub) return true;
  }
  return false;
}

/* With interrupts the thread sleeps until the controller posts an event;
   hubs report port changes only when asked, so they are still polled. */
static void usb_thread(void *arg) {
  (void)arg;
  /* Keep the big kernel lock for good; kthread_sleep_ms() lets go of it
     while the thread sleeps. */
  (void)irq_save();
  uint64_t next_hub_poll = 0;
  for (;;) {
    usb_poll();
    fn_recover_all();
    uint64_t now = tsc_ns() / 1000000ULL;
    for (unsigned i = 0; i < g_hc_count; i++) {
      struct xhci *hc = &g_hcs[i];
      if (hc->port_dirty) scan_root_ports(hc);
      if (now >= next_hub_poll) poll_hubs(hc);
    }
    if (now >= next_hub_poll) next_hub_poll = now + HUB_POLL_MS;
    if (all_interrupt_driven()) {
      kthread_wait(&g_usb_event, any_hub() ? HUB_POLL_MS : 0);
    } else {
      kthread_sleep_ms(USB_THREAD_SLEEP_MS);
    }
  }
}

void usb_init(void) {
  pci_enumerate(find_xhci, NULL);
  if (g_hc_count == 0) {
    kprintf("[usb] brak kontrolera xhci\n");
    return;
  }
  /* Give devices time to connect after the reset, enumerate what is already
     plugged in before userspace starts, then hand over to the thread. */
  mdelay(50);
  for (unsigned i = 0; i < g_hc_count; i++) scan_root_ports(&g_hcs[i]);
  kthread_create("usb", usb_thread, NULL, SCHED_NORMAL, -10);
}

void usb_poll(void) {
  for (unsigned i = 0; i < g_hc_count; i++) {
    struct xhci *hc = &g_hcs[i];
    if (!hc->ready) continue;
    struct trb ev;
    while (ev_next(hc, &ev)) dispatch_async(hc, &ev);
  }
}
