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

void pic_unmask(unsigned irq) {
  uint16_t port = irq < 8 ? PIC1_DATA : PIC2_DATA;
  outb(port, inb(port) & (uint8_t)~(1U << (irq & 7)));
}

void pic_mask(unsigned irq) {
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
