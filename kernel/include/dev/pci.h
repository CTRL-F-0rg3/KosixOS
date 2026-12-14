#ifndef KOSIX_DEV_PCI_H
#define KOSIX_DEV_PCI_H

#include <stdbool.h>
#include <stdint.h>

typedef struct pci_dev {
  uint8_t bus;
  uint8_t slot;
  uint8_t func;
  uint16_t vendor;
  uint16_t device;
  uint8_t class_code;
  uint8_t subclass;
  uint8_t prog_if;
} pci_dev_t;

typedef bool (*pci_visit_fn)(const pci_dev_t *dev, void *ctx);

uint32_t pci_read32(uint8_t bus, uint8_t slot, uint8_t func, uint8_t off);
void pci_write32(uint8_t bus, uint8_t slot, uint8_t func, uint8_t off, uint32_t val);
void pci_enumerate(pci_visit_fn visit, void *ctx);
uint64_t pci_bar(const pci_dev_t *dev, unsigned index);
void pci_enable_bus_master(const pci_dev_t *dev);

/* Message signalled interrupts (MSI, else MSI-X vector 0) for kernel
   drivers. The handler runs in interrupt context with the BKL held. */
typedef void (*pci_msi_fn)(void *ctx);
bool pci_msi_attach(const pci_dev_t *dev, pci_msi_fn fn, void *ctx);
void pci_msi_dispatch(unsigned vec);

#endif
