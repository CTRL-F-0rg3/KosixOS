#include "arch.h"
#include "x86.h"
#include <stdint.h>

struct idt_entry {
  uint16_t off_lo;
  uint16_t sel;
  uint8_t ist;
  uint8_t type;
  uint16_t off_mid;
  uint32_t off_hi;
  uint32_t zero;
} __attribute__((packed));

struct idt_ptr {
  uint16_t limit;
  uint64_t base;
} __attribute__((packed));

extern uint64_t isr_table[256];
extern void syscall_entry(void);

static struct idt_entry g_idt[256];

static void set_gate(int n, uint64_t handler, uint8_t ist) {
  g_idt[n].off_lo = handler & 0xFFFF;
  g_idt[n].sel = GDT_KCODE;
  g_idt[n].ist = ist;
  g_idt[n].type = 0x8E; /* present, DPL0, 64-bit interrupt gate */
  g_idt[n].off_mid = (handler >> 16) & 0xFFFF;
  g_idt[n].off_hi = (uint32_t)(handler >> 32);
  g_idt[n].zero = 0;
}

void idt_init(void) {
  /* Double fault and NMI / machine check run on their own IST stack. */
  for (int i = 0; i < 256; i++) set_gate(i, isr_table[i], (i == 8 || i == 2 || i == 18) ? 1 : 0);
  idt_load();
}

void idt_load(void) {
  struct idt_ptr ptr = {.limit = sizeof(g_idt) - 1, .base = (uint64_t)g_idt};
  __asm__ volatile("lidt %0" : : "m"(ptr));
}

void syscall_init(void) {
  wrmsr(MSR_EFER, rdmsr(MSR_EFER) | 1ULL | (1ULL << 11));
  wrmsr(MSR_STAR, ((uint64_t)0x10 << 48) | ((uint64_t)GDT_KCODE << 32));
  wrmsr(MSR_LSTAR, (uint64_t)syscall_entry);
  wrmsr(MSR_FMASK, 0x47700);
}
