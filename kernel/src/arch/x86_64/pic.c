#include "arch.h"
#include "x86.h"

#define PIC1_CMD 0x20
#define PIC1_DATA 0x21
#define PIC2_CMD 0xA0
#define PIC2_DATA 0xA1

void pic_init(void) {
  outb(PIC1_CMD, 0x11);
  io_wait();
  outb(PIC2_CMD, 0x11);
  io_wait();
  outb(PIC1_DATA, IRQ_BASE);
  io_wait();
  outb(PIC2_DATA, IRQ_BASE + 8);
  io_wait();
  outb(PIC1_DATA, 4);
  io_wait();
  outb(PIC2_DATA, 2);
  io_wait();
  outb(PIC1_DATA, 1);
  io_wait();
  outb(PIC2_DATA, 1);
  io_wait();
  outb(PIC1_DATA, 0xFB);
  outb(PIC2_DATA, 0xFF);
}

/* Remapped and fully masked: used once the I/O APIC takes over. */
void pic_disable(void) {
  outb(PIC1_DATA, 0xFF);
  outb(PIC2_DATA, 0xFF);
}

void pic_unmask(unsigned irq) {
  if (irq >= 16) return;
  uint16_t port = irq < 8 ? PIC1_DATA : PIC2_DATA;
  outb(port, inb(port) & (uint8_t)~(1U << (irq & 7)));
}

void pic_mask(unsigned irq) {
  if (irq >= 16) return;
  uint16_t port = irq < 8 ? PIC1_DATA : PIC2_DATA;
  outb(port, inb(port) | (uint8_t)(1U << (irq & 7)));
}

void pic_eoi(unsigned irq) {
  if (irq >= 8) outb(PIC2_CMD, 0x20);
  outb(PIC1_CMD, 0x20);
}

void pit_init(unsigned hz) {
  unsigned div = 1193182U / hz;
  outb(0x43, 0x36);
  outb(0x40, div & 0xFF);
  outb(0x40, (div >> 8) & 0xFF);
}

/* A spurious IRQ 7/15 has no bit set in the in-service register. Slave
 * spurious interrupts still need an EOI on the master. */
bool irq_spurious(unsigned irq) {
  uint16_t cmd = irq < 8 ? PIC1_CMD : PIC2_CMD;
  outb(cmd, 0x0B);
  uint8_t isr = inb(cmd);
  if (isr & (1U << (irq & 7))) return false;
  if (irq >= 8) outb(PIC1_CMD, 0x20);
  return true;
}
