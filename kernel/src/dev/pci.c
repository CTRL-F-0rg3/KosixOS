#include "dev/pci.h"
#include "arch.h"
#include "mm/vmm.h"
#include "x86.h"

#define CAP_MSI 0x05
#define CAP_MSIX 0x11
#define MSI_ADDRESS 0xFEE00000U

uint32_t pci_read32(uint8_t bus, uint8_t slot, uint8_t func, uint8_t off) {
  outl(0xCF8, 0x80000000U | ((uint32_t)bus << 16) | ((uint32_t)slot << 11) | ((uint32_t)func << 8) | (off & 0xFC));
  return inl(0xCFC);
}

void pci_write32(uint8_t bus, uint8_t slot, uint8_t func, uint8_t off, uint32_t val) {
  outl(0xCF8, 0x80000000U | ((uint32_t)bus << 16) | ((uint32_t)slot << 11) | ((uint32_t)func << 8) | (off & 0xFC));
  outl(0xCFC, val);
}

void pci_enumerate(pci_visit_fn visit, void *ctx) {
  for (unsigned bus = 0; bus < 256; bus++) {
    for (uint8_t slot = 0; slot < 32; slot++) {
      for (uint8_t func = 0; func < 8; func++) {
        uint32_t id = pci_read32((uint8_t)bus, slot, func, 0);
        if ((id & 0xFFFF) == 0xFFFF) {
          if (func == 0) break;
          continue;
        }
        uint32_t cls = pci_read32((uint8_t)bus, slot, func, 8);
        pci_dev_t dev = {
            .bus = (uint8_t)bus,
            .slot = slot,
            .func = func,
            .vendor = id & 0xFFFF,
            .device = id >> 16,
            .class_code = cls >> 24,
            .subclass = (cls >> 16) & 0xFF,
            .prog_if = (cls >> 8) & 0xFF,
        };
        if (!visit(&dev, ctx)) return;
        if (func == 0 && !(pci_read32((uint8_t)bus, slot, 0, 0x0C) & 0x00800000U)) break;
      }
    }
  }
}

uint64_t pci_bar(const pci_dev_t *dev, unsigned index) {
  uint8_t off = (uint8_t)(0x10 + index * 4);
  uint32_t lo = pci_read32(dev->bus, dev->slot, dev->func, off);
  if (lo & 1) return lo & ~3U;
  uint64_t addr = lo & ~0xFULL;
  if (((lo >> 1) & 3) == 2) addr |= (uint64_t)pci_read32(dev->bus, dev->slot, dev->func, (uint8_t)(off + 4)) << 32;
  return addr;
}

void pci_enable_bus_master(const pci_dev_t *dev) {
  uint32_t cmd = pci_read32(dev->bus, dev->slot, dev->func, 4);
  cmd |= (1U << 1) | (1U << 2);
  cmd &= ~(1U << 10);
  pci_write32(dev->bus, dev->slot, dev->func, 4, cmd);
}

static uint8_t cfg8(const pci_dev_t *d, uint8_t off) {
  return (uint8_t)(pci_read32(d->bus, d->slot, d->func, off) >> ((off & 3) * 8));
}

static uint16_t cfg16(const pci_dev_t *d, uint8_t off) {
  return (uint16_t)(pci_read32(d->bus, d->slot, d->func, off) >> ((off & 2) * 8));
}

static void cfg16_write(const pci_dev_t *d, uint8_t off, uint16_t v) {
  uint32_t word = pci_read32(d->bus, d->slot, d->func, off);
  unsigned shift = (off & 2) * 8;
  word = (word & ~(0xFFFFU << shift)) | ((uint32_t)v << shift);
  pci_write32(d->bus, d->slot, d->func, off, word);
}

static uint8_t find_cap(const pci_dev_t *d, uint8_t id) {
  if (!(cfg16(d, 0x06) & (1U << 4))) return 0;
  uint8_t off = cfg8(d, 0x34) & 0xFC;
  for (int guard = 0; off != 0 && guard < 48; guard++) {
    if (cfg8(d, off) == id) return off;
    off = cfg8(d, (uint8_t)(off + 1)) & 0xFC;
  }
  return 0;
}

/* --------------------------------------------------- message interrupts */

struct msi_handler {
  pci_msi_fn fn;
  void *ctx;
};

static struct msi_handler g_msi[VEC_MSI_COUNT];

static void disable_intx(const pci_dev_t *d) {
  uint32_t cmd = pci_read32(d->bus, d->slot, d->func, 4);
  pci_write32(d->bus, d->slot, d->func, 4, cmd | (1U << 10));
}

static bool setup_msi(const pci_dev_t *d, uint8_t cap, uint32_t addr, uint8_t vec) {
  uint16_t ctl = cfg16(d, (uint8_t)(cap + 2));
  bool wide = ctl & (1U << 7);
  pci_write32(d->bus, d->slot, d->func, (uint8_t)(cap + 4), addr);
  if (wide) pci_write32(d->bus, d->slot, d->func, (uint8_t)(cap + 8), 0);
  uint8_t data = (uint8_t)(cap + (wide ? 12 : 8));
  cfg16_write(d, data, vec);
  if (ctl & (1U << 8)) pci_write32(d->bus, d->slot, d->func, (uint8_t)(data + 4), 0);
  cfg16_write(d, (uint8_t)(cap + 2), (uint16_t)((ctl & ~0x70U) | 1U));
  return true;
}

static bool setup_msix(const pci_dev_t *d, uint8_t cap, uint32_t addr, uint8_t vec) {
  uint16_t ctl = cfg16(d, (uint8_t)(cap + 2));
  uint32_t table = pci_read32(d->bus, d->slot, d->func, (uint8_t)(cap + 4));
  uint64_t bar = pci_bar(d, table & 7);
  if (bar == 0) return false;
  uint32_t entries = (ctl & 0x7FFU) + 1;
  volatile uint32_t *t = vmm_map_mmio(bar + (table & ~7U), entries * 16);
  if (t == NULL) return false;
  cfg16_write(d, (uint8_t)(cap + 2), (uint16_t)(ctl | (1U << 15) | (1U << 14)));
  t[0] = addr;
  t[1] = 0;
  t[2] = vec;
  t[3] = 0;
  for (uint32_t i = 1; i < entries; i++) t[i * 4 + 3] = 1;
  cfg16_write(d, (uint8_t)(cap + 2), (uint16_t)((ctl | (1U << 15)) & ~(1U << 14)));
  return true;
}

bool pci_msi_attach(const pci_dev_t *dev, pci_msi_fn fn, void *ctx) {
  if (!apic_active()) return false;
  unsigned slot = 0;
  while (slot < VEC_MSI_COUNT && g_msi[slot].fn != NULL) slot++;
  if (slot == VEC_MSI_COUNT) return false;
  uint8_t vec = (uint8_t)(VEC_MSI_BASE + slot);
  /* Device interrupts go to the bootstrap CPU (see smp.h). */
  uint32_t addr = MSI_ADDRESS | (apic_bsp_id() << 12);
  uint8_t msi = find_cap(dev, CAP_MSI);
  uint8_t msix = find_cap(dev, CAP_MSIX);
  g_msi[slot] = (struct msi_handler){fn, ctx};
  bool ok = (msi != 0 && setup_msi(dev, msi, addr, vec)) || (msix != 0 && setup_msix(dev, msix, addr, vec));
  if (!ok) {
    g_msi[slot] = (struct msi_handler){0};
    return false;
  }
  disable_intx(dev);
  return true;
}

void pci_msi_dispatch(unsigned vec) {
  struct msi_handler *h = &g_msi[vec - VEC_MSI_BASE];
  if (h->fn != NULL) h->fn(h->ctx);
  apic_eoi();
}
