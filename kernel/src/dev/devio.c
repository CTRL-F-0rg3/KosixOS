#include "dev/devio.h"
#include "arch.h"
#include "dev/pci.h"
#include "kstring.h"
#include "console.h"
#include "proc.h"
#include "x86.h"

#define ISA_LINES 16
/* Lines 16..31 are message signalled interrupts of PCI devices. */
#define DRIVER_LINES 32

struct irq_line {
  int owner;
  uint32_t pending;
  bool msi;
  uint32_t bdf;
};

static struct dev_info g_devs[DEV_MAX];
static size_t g_dev_count;
static struct irq_line g_irqs[DRIVER_LINES];

static uint64_t bar_size(const pci_dev_t *d, unsigned i, bool *io, bool *wide) {
  uint8_t off = (uint8_t)(0x10 + i * 4);
  uint32_t orig = pci_read32(d->bus, d->slot, d->func, off);
  *io = orig & 1;
  *wide = !*io && ((orig >> 1) & 3) == 2;
  pci_write32(d->bus, d->slot, d->func, off, 0xFFFFFFFFU);
  uint32_t lo = pci_read32(d->bus, d->slot, d->func, off);
  pci_write32(d->bus, d->slot, d->func, off, orig);
  uint64_t mask = *io ? (lo & ~3U) | 0xFFFF0000U : lo & ~0xFU;
  uint64_t hi = 0xFFFFFFFFU;
  if (*wide) {
    uint8_t off2 = (uint8_t)(off + 4);
    uint32_t orig2 = pci_read32(d->bus, d->slot, d->func, off2);
    pci_write32(d->bus, d->slot, d->func, off2, 0xFFFFFFFFU);
    hi = pci_read32(d->bus, d->slot, d->func, off2);
    pci_write32(d->bus, d->slot, d->func, off2, orig2);
  }
  uint64_t full = (hi << 32) | (uint32_t)mask;
  if ((uint32_t)mask == 0 && !*wide) return 0;
  return ~full + 1;
}

static bool collect(const pci_dev_t *d, void *ctx) {
  (void)ctx;
  if (g_dev_count >= DEV_MAX) return false;
  struct dev_info *out = &g_devs[g_dev_count++];
  memset(out, 0, sizeof(*out));
  out->bus = d->bus;
  out->slot = d->slot;
  out->func = d->func;
  out->vendor = d->vendor;
  out->device = d->device;
  out->class_code = d->class_code;
  out->subclass = d->subclass;
  out->prog_if = d->prog_if;
  out->revision = pci_read32(d->bus, d->slot, d->func, 8) & 0xFF;
  out->irq = pci_read32(d->bus, d->slot, d->func, 0x3C) & 0xFF;
  uint32_t header = (pci_read32(d->bus, d->slot, d->func, 0x0C) >> 16) & 0x7F;
  unsigned bars = header == 0 ? 6 : header == 1 ? 2 : 0;
  uint32_t cmd = pci_read32(d->bus, d->slot, d->func, 4);
  pci_write32(d->bus, d->slot, d->func, 4, cmd & ~3U);
  for (unsigned i = 0; i < bars; i++) {
    bool io, wide;
    uint64_t size = bar_size(d, i, &io, &wide);
    out->bar[i] = pci_bar(d, i);
    out->bar_size[i] = size;
    if (io) out->bar_io |= 1U << i;
    if (wide) i++;
  }
  pci_write32(d->bus, d->slot, d->func, 4, cmd);
  return true;
}

#define FOUR_GIB 0x100000000ULL
#define ASSIGN_GAP 0x100000ULL

static uint64_t align_up(uint64_t v, uint64_t a) { return (v + a - 1) & ~(a - 1); }

static uint8_t header_type(const struct dev_info *d) { return (pci_read32(d->bus, d->slot, d->func, 0x0C) >> 16) & 0x7F; }

static uint64_t bridge_prefetch_end(const struct dev_info *d) {
  uint32_t v = pci_read32(d->bus, d->slot, d->func, 0x24);
  uint64_t base = (uint64_t)(v & 0xFFF0) << 16;
  uint64_t limit = ((uint64_t)(v >> 16) & 0xFFF0) << 16 | 0xFFFFF;
  if ((v & 0xF) == 1) {
    base |= (uint64_t)pci_read32(d->bus, d->slot, d->func, 0x28) << 32;
    limit |= (uint64_t)pci_read32(d->bus, d->slot, d->func, 0x2C) << 32;
  }
  return base <= limit ? limit + 1 : 0;
}

/* End of everything already decoded above 4 GiB: device BARs and the
 * prefetchable windows of bridges. */
static uint64_t used_high_end(void) {
  uint64_t end = 0;
  for (size_t i = 0; i < g_dev_count; i++) {
    const struct dev_info *d = &g_devs[i];
    for (unsigned b = 0; b < DEV_BARS; b++) {
      uint64_t e = d->bar[b] + d->bar_size[b];
      if (!(d->bar_io & (1U << b)) && d->bar[b] >= FOUR_GIB && e > end) end = e;
    }
    if (header_type(d) == 1) {
      uint64_t e = bridge_prefetch_end(d);
      if (e > FOUR_GIB && e > end) end = e;
    }
  }
  return end;
}

/* Firmware may leave BARs of devices it did not use itself (Intel serial IO
 * I2C controllers, for one) unassigned for the OS to place, as Linux does.
 * 64-bit BARs go right above the highest decoded address. */
static void assign_unset_bars(void) {
  uint64_t next = used_high_end();
  if (next == 0) return;
  next = align_up(next, ASSIGN_GAP) + ASSIGN_GAP;
  for (size_t i = 0; i < g_dev_count; i++) {
    struct dev_info *d = &g_devs[i];
    if (header_type(d) != 0) continue;
    for (unsigned b = 0; b < DEV_BARS; b++) {
      if (d->bar[b] != 0 || d->bar_size[b] == 0 || (d->bar_io & (1U << b))) continue;
      uint8_t off = (uint8_t)(0x10 + b * 4);
      uint32_t lo = pci_read32(d->bus, d->slot, d->func, off);
      bool wide = ((lo >> 1) & 3) == 2;
      if (!wide) {
        kprintf("[dev] %02x:%02x.%u BAR%u nieprzypisany (32-bit), pomijam\n", d->bus, d->slot, d->func, b);
        continue;
      }
      uint64_t size = d->bar_size[b] < 0x1000 ? 0x1000 : d->bar_size[b];
      uint64_t addr = align_up(next, size);
      uint32_t cmd = pci_read32(d->bus, d->slot, d->func, 4);
      pci_write32(d->bus, d->slot, d->func, 4, cmd & ~2U);
      pci_write32(d->bus, d->slot, d->func, off, (uint32_t)addr | (lo & 0xF));
      pci_write32(d->bus, d->slot, d->func, (uint8_t)(off + 4), (uint32_t)(addr >> 32));
      pci_write32(d->bus, d->slot, d->func, 4, cmd);
      d->bar[b] = addr;
      kprintf("[dev] %02x:%02x.%u %04x:%04x BAR%u przypisany: %lx (%lx B)\n", d->bus, d->slot, d->func, d->vendor, d->device, b, d->bar[b], size);
      next = addr + size;
      b++;
    }
  }
}

void devio_init(void) {
  g_dev_count = 0;
  pci_enumerate(collect, NULL);
  kprintf("[dev] %u urządzeń PCI\n", (unsigned)g_dev_count);
  assign_unset_bars();
}


size_t devio_list(struct dev_info *out, size_t max) {
  size_t n = g_dev_count < max ? g_dev_count : max;
  memcpy(out, g_devs, n * sizeof(struct dev_info));
  return g_dev_count;
}

const struct dev_info *devio_find(uint32_t bdf) {
  for (size_t i = 0; i < g_dev_count; i++) {
    const struct dev_info *d = &g_devs[i];
    if (((uint32_t)d->bus << 8 | (uint32_t)d->slot << 3 | d->func) == bdf) return d;
  }
  return NULL;
}

bool devio_port_allowed(uint32_t port, unsigned width) {
  static const uint16_t denied[][2] = {{0x20, 0x21}, {0xA0, 0xA1}, {0x40, 0x43}, {0xCF8, 0xCFF}, {0x4D0, 0x4D1}, {0x3F8, 0x3FF}};
  if (port > 0xFFFF || port + width - 1 > 0xFFFF) return false;
  for (size_t i = 0; i < sizeof(denied) / sizeof(denied[0]); i++) {
    if (port <= denied[i][1] && port + width - 1 >= denied[i][0]) return false;
  }
  return true;
}

int64_t devio_pio(unsigned op, uint32_t port, uint32_t value) {
  static const unsigned widths[] = {1, 2, 4, 1, 2, 4};
  if (op > PIO_OUTL || !devio_port_allowed(port, widths[op])) return -1;
  uint16_t p = (uint16_t)port;
  switch (op) {
  case PIO_INB: return inb(p);
  case PIO_INW: return inw(p);
  case PIO_INL: return inl(p);
  case PIO_OUTB: outb(p, (uint8_t)value); return 0;
  case PIO_OUTW: outw(p, (uint16_t)value); return 0;
  default: outl(p, value); return 0;
  }
}

static bool irq_routable(unsigned irq) { return irq > 0 && irq < ISA_LINES && irq != 2; }

int irq_claim(unsigned irq, int pid) {
  if (!irq_routable(irq)) return -1;
  struct irq_line *l = &g_irqs[irq];
  if (l->owner != 0 && l->owner != pid && proc_by_pid(l->owner) != NULL) return -2;
  l->owner = pid;
  l->pending = 0;
  irq_line_unmask(irq);
  return 0;
}

/* The owner is woken from an IRQ wait and from waiting on its schemes, so
   a driver daemon can sleep on both at once. MSI lines are never masked:
   the device stops interrupting until the driver acknowledges it. */
static void msi_fire(void *ctx) {
  struct irq_line *l = ctx;
  if (l->owner == 0) return;
  proc_t *owner = proc_by_pid(l->owner);
  if (owner == NULL) {
    l->owner = 0;
    return;
  }
  l->pending++;
  owner->group->irq_kick = true;
  proc_wake_waiting(W_IRQ, (uint64_t)l->owner);
  proc_wake_waiting(W_SCHEME_RECV, (uint64_t)l->owner);
}

int irq_claim_msi(uint32_t bdf, int pid) {
  struct irq_line *unused = NULL;
  for (unsigned i = ISA_LINES; i < DRIVER_LINES; i++) {
    struct irq_line *l = &g_irqs[i];
    if (l->msi && l->bdf == bdf) {
      if (l->owner != 0 && l->owner != pid && proc_by_pid(l->owner) != NULL) return -2;
      l->owner = pid;
      l->pending = 0;
      return (int)i;
    }
    if (!l->msi && unused == NULL) unused = l;
  }
  if (unused == NULL || devio_find(bdf) == NULL) return -1;
  pci_dev_t dev = {.bus = (uint8_t)(bdf >> 8), .slot = (uint8_t)((bdf >> 3) & 0x1F), .func = (uint8_t)(bdf & 7)};
  if (!pci_msi_attach(&dev, msi_fire, unused)) return -1;
  *unused = (struct irq_line){.owner = pid, .msi = true, .bdf = bdf};
  return (int)(unused - g_irqs);
}

int irq_release(unsigned irq, int pid) {
  if (irq >= DRIVER_LINES || g_irqs[irq].owner != pid) return -1;
  if (!g_irqs[irq].msi && !irq_routable(irq)) return -1;
  g_irqs[irq].owner = 0;
  g_irqs[irq].pending = 0;
  if (!g_irqs[irq].msi) irq_line_mask(irq);
  return 0;
}

uint32_t irq_take(int pid, uint32_t mask) {
  uint32_t fired = 0;
  for (unsigned i = 1; i < DRIVER_LINES; i++) {
    struct irq_line *l = &g_irqs[i];
    if (l->owner != pid || !(mask & (1U << i)) || l->pending == 0) continue;
    l->pending = 0;
    fired |= 1U << i;
    if (!l->msi) irq_line_unmask(i);
  }
  return fired;
}

bool irq_fire(unsigned irq) {
  if (irq >= ISA_LINES || g_irqs[irq].owner == 0) return false;
  struct irq_line *l = &g_irqs[irq];
  if (proc_by_pid(l->owner) == NULL) {
    l->owner = 0;
    irq_line_mask(irq);
    return true;
  }
  l->pending++;
  irq_line_mask(irq);
  proc_wake_waiting(W_IRQ, (uint64_t)l->owner);
  return true;
}

void irq_proc_exit(int pid) {
  for (unsigned i = 1; i < DRIVER_LINES; i++) {
    if (g_irqs[i].owner == pid) irq_release(i, pid);
  }
}
