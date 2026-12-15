/*
 * Packet devices: a slot per adapter with a receive queue that the owning
 * daemon drains with SYS_PKT_RECV. Drivers deliver from the USB thread;
 * syscalls and drivers meet under the big kernel lock (irq_save).
 */
#include "dev/pktdev.h"
#include "console.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "x86.h"

#define RX_SLOTS 64
#define RX_PAGES (RX_SLOTS * PKT_MAX_LEN / 4096)

struct rx_slot {
  uint16_t len;
  uint8_t type;
};

struct pkt_dev {
  struct pkt_info info;
  const struct pkt_ops *ops;
  void *ctx;
  uint64_t rx_phys;
  uint8_t *rx;
  struct rx_slot slots[RX_SLOTS];
  unsigned head, count;
  uint64_t dropped;
};

static struct pkt_dev g_pkt[PKT_MAX_DEVS];

static void copy_name(char *dst, size_t cap, const char *src) {
  size_t n = src ? strlen(src) : 0;
  if (n >= cap) n = cap - 1;
  memcpy(dst, src, n);
  dst[n] = 0;
}

int pkt_register(uint8_t kind, const char *driver, const char *model, uint16_t vendor, uint16_t product,
                 const struct pkt_ops *ops, void *ctx) {
  uint64_t f = irq_save();
  int idx = -1;
  for (int i = 0; i < PKT_MAX_DEVS && idx < 0; i++) {
    if (!(g_pkt[i].info.flags & PKT_F_PRESENT)) idx = i;
  }
  if (idx >= 0) {
    struct pkt_dev *p = &g_pkt[idx];
    if (p->rx == NULL) {
      p->rx_phys = pmm_alloc_pages(RX_PAGES);
      p->rx = p->rx_phys ? phys_to_virt(p->rx_phys) : NULL;
    }
    if (p->rx == NULL) {
      idx = -1;
    } else {
      uint16_t generation = (uint16_t)(p->info.generation + 1);
      memset(&p->info, 0, sizeof(p->info));
      p->info.kind = kind;
      p->info.flags = PKT_F_PRESENT;
      p->info.generation = generation;
      p->info.vendor = vendor;
      p->info.product = product;
      copy_name(p->info.driver, sizeof(p->info.driver), driver);
      copy_name(p->info.model, sizeof(p->info.model), model);
      p->ops = ops;
      p->ctx = ctx;
      p->head = p->count = 0;
      p->dropped = 0;
    }
  }
  irq_restore(f);
  if (idx >= 0) kprintf("[pkt] %d: %s %s (%04x:%04x)\n", idx, driver, model, vendor, product);
  return idx;
}

void pkt_set_addr(int dev, const uint8_t addr[6]) {
  if (dev >= 0 && dev < PKT_MAX_DEVS) memcpy(g_pkt[dev].info.addr, addr, 6);
}

void pkt_set_link(int dev, bool up) {
  if (dev < 0 || dev >= PKT_MAX_DEVS) return;
  if (up) {
    g_pkt[dev].info.flags |= PKT_F_LINK;
  } else {
    g_pkt[dev].info.flags &= (uint8_t)~PKT_F_LINK;
  }
}

void pkt_deliver(int dev, uint8_t type, const uint8_t *data, uint32_t len) {
  if (dev < 0 || dev >= PKT_MAX_DEVS || len == 0 || len > PKT_MAX_LEN) return;
  struct pkt_dev *p = &g_pkt[dev];
  if (!(p->info.flags & PKT_F_PRESENT)) return;
  if (p->count == RX_SLOTS) {
    p->dropped++;
    return;
  }
  unsigned at = (p->head + p->count) % RX_SLOTS;
  memcpy(p->rx + (size_t)at * PKT_MAX_LEN, data, len);
  p->slots[at] = (struct rx_slot){.len = (uint16_t)len, .type = type};
  p->count++;
}

void pkt_unregister(int dev) {
  if (dev < 0 || dev >= PKT_MAX_DEVS) return;
  uint64_t f = irq_save();
  struct pkt_dev *p = &g_pkt[dev];
  p->info.flags = 0;
  p->ops = NULL;
  p->ctx = NULL;
  p->count = 0;
  irq_restore(f);
  kprintf("[pkt] %d: odłączono\n", dev);
}

size_t pkt_list(struct pkt_info *out, size_t max) {
  size_t n = 0;
  for (int i = 0; i < PKT_MAX_DEVS && (size_t)i < max; i++) {
    out[i] = g_pkt[i].info;
    if (g_pkt[i].info.generation != 0) n = (size_t)i + 1;
  }
  return n;
}

/* A handle is slot | generation << 8, so a replugged adapter is a new device. */
static struct pkt_dev *by_handle(uint64_t handle) {
  unsigned slot = handle & 0xFF;
  if (slot >= PKT_MAX_DEVS) return NULL;
  struct pkt_dev *p = &g_pkt[slot];
  if (!(p->info.flags & PKT_F_PRESENT) || p->info.generation != (uint16_t)(handle >> 8)) return NULL;
  return p;
}

int64_t pkt_send(uint64_t handle, uint8_t type, const uint8_t *data, uint32_t len) {
  if (len == 0 || len > PKT_MAX_LEN) return -1;
  uint64_t f = irq_save();
  struct pkt_dev *p = by_handle(handle);
  int64_t rc = -2;
  if (p != NULL) rc = p->ops->send(p->ctx, type, data, len) ? 0 : -3;
  irq_restore(f);
  return rc;
}

/* Returns len | type << 32, 0 when the queue is empty, -2 when the device is gone. */
int64_t pkt_recv(uint64_t handle, uint8_t *out, uint32_t cap) {
  uint64_t f = irq_save();
  struct pkt_dev *p = by_handle(handle);
  int64_t rc = -2;
  if (p != NULL) {
    rc = 0;
    if (p->count > 0) {
      struct rx_slot s = p->slots[p->head];
      uint32_t n = s.len < cap ? s.len : cap;
      memcpy(out, p->rx + (size_t)p->head * PKT_MAX_LEN, n);
      p->head = (p->head + 1) % RX_SLOTS;
      p->count--;
      rc = (int64_t)n | ((int64_t)s.type << 32);
    }
  }
  irq_restore(f);
  return rc;
}
