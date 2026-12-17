#ifndef KOSIX_DEV_DEVIO_H
#define KOSIX_DEV_DEVIO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define DEV_MAX 128
#define DEV_BARS 6
/* sys_dev_map handle for a raw chipset MMIO range instead of a PCI BAR */
#define DEV_MAP_PHYS 0xFFFFFFFFULL

enum pio_op {
  PIO_INB = 0,
  PIO_INW = 1,
  PIO_INL = 2,
  PIO_OUTB = 3,
  PIO_OUTW = 4,
  PIO_OUTL = 5,
};

enum irq_op {
  IRQ_CLAIM = 0,
  IRQ_WAIT = 1,
  IRQ_RELEASE = 2,
  IRQ_CLAIM_MSI = 3, /* a1 = bus << 8 | slot << 3 | func; returns the line */
};

struct dev_info {
  uint8_t bus;
  uint8_t slot;
  uint8_t func;
  uint8_t irq;
  uint16_t vendor;
  uint16_t device;
  uint8_t class_code;
  uint8_t subclass;
  uint8_t prog_if;
  uint8_t revision;
  uint32_t bar_io;
  uint64_t bar[DEV_BARS];
  uint64_t bar_size[DEV_BARS];
};

void devio_init(void);
size_t devio_list(struct dev_info *out, size_t max);
const struct dev_info *devio_find(uint32_t bdf);
bool devio_port_allowed(uint32_t port, unsigned width);
int64_t devio_pio(unsigned op, uint32_t port, uint32_t value);

int irq_claim(unsigned irq, int pid);
int irq_claim_msi(uint32_t bdf, int pid);
int irq_release(unsigned irq, int pid);
uint32_t irq_take(int pid, uint32_t mask);
bool irq_fire(unsigned irq);
void irq_proc_exit(int pid);

#endif
