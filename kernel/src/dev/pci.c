#include "dev/pci.h"
#include "x86.h"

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
