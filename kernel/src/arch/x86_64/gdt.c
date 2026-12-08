#include "arch.h"
#include "kstring.h"
#include <stdint.h>

struct tss {
  uint32_t reserved0;
  uint64_t rsp[3];
  uint64_t reserved1;
  uint64_t ist[7];
  uint64_t reserved2;
  uint16_t reserved3;
  uint16_t iomap_base;
} __attribute__((packed));

struct gdt_ptr {
  uint16_t limit;
  uint64_t base;
} __attribute__((packed));

static uint64_t g_gdt[7];
static struct tss g_tss;
static uint8_t g_ist_stack[16384] __attribute__((aligned(16)));
static uint8_t g_boot_stack[16384] __attribute__((aligned(16)));

uint64_t cpu_kstack_top;
uint64_t cpu_user_rsp;

void arch_set_kernel_stack(uint64_t top) {
  g_tss.rsp[0] = top;
  cpu_kstack_top = top;
}

void gdt_init(void) {
  g_gdt[0] = 0;
  g_gdt[1] = 0x00AF9A000000FFFFULL;
  g_gdt[2] = 0x00CF92000000FFFFULL;
  g_gdt[3] = 0x00CFF2000000FFFFULL;
  g_gdt[4] = 0x00AFFA000000FFFFULL;

  memset(&g_tss, 0, sizeof(g_tss));
  g_tss.iomap_base = sizeof(g_tss);
  g_tss.ist[0] = (uint64_t)(g_ist_stack + sizeof(g_ist_stack));
  arch_set_kernel_stack((uint64_t)(g_boot_stack + sizeof(g_boot_stack)));

  uint64_t base = (uint64_t)&g_tss;
  uint64_t limit = sizeof(g_tss) - 1;
  g_gdt[5] = (limit & 0xFFFF) | ((base & 0xFFFFFF) << 16) | (0x89ULL << 40) |
             (((limit >> 16) & 0xF) << 48) | (((base >> 24) & 0xFF) << 56);
  g_gdt[6] = base >> 32;

  struct gdt_ptr ptr = {.limit = sizeof(g_gdt) - 1, .base = (uint64_t)g_gdt};
  __asm__ volatile(
      "lgdt %0\n"
      "pushq %1\n"
      "leaq 1f(%%rip), %%rax\n"
      "pushq %%rax\n"
      "lretq\n"
      "1:\n"
      "movw %w2, %%ax\n"
      "movw %%ax, %%ds\n"
      "movw %%ax, %%es\n"
      "movw %%ax, %%ss\n"
      "xorw %%ax, %%ax\n"
      "movw %%ax, %%fs\n"
      "movw %%ax, %%gs\n"
      "ltr %w3\n"
      :
      : "m"(ptr), "i"(GDT_KCODE), "r"(GDT_KDATA), "r"(GDT_TSS)
      : "rax", "memory");
}
