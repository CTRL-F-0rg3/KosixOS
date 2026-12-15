/*
 * One GDT shared by all CPUs: the four flat segments followed by a TSS
 * descriptor per CPU (selector GDT_TSS + 16 * cpu). The task register
 * therefore doubles as a cheap CPU number (see this_cpu() in smp.c).
 */
#include "arch.h"
#include "kstring.h"
#include "smp.h"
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

#define IST_SIZE 16384

static uint64_t g_gdt[5 + 2 * SMP_MAX_CPUS];
static struct tss g_tss[SMP_MAX_CPUS];
static uint8_t g_ist_stack[SMP_MAX_CPUS][IST_SIZE] __attribute__((aligned(16)));
static uint8_t g_boot_stack[16384] __attribute__((aligned(16)));

void arch_set_kernel_stack(uint64_t top) {
  struct cpu *c = this_cpu();
  g_tss[c->index].rsp[0] = top;
  c->kstack_top = top;
}

static void load(unsigned index) {
  struct gdt_ptr ptr = {.limit = sizeof(g_gdt) - 1, .base = (uint64_t)g_gdt};
  uint16_t tss_sel = (uint16_t)(GDT_TSS + 16U * index);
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
      : "m"(ptr), "i"(GDT_KCODE), "r"(GDT_KDATA), "r"(tss_sel)
      : "rax", "memory");
}

void gdt_init_cpu(unsigned index) {
  struct tss *t = &g_tss[index];
  memset(t, 0, sizeof(*t));
  t->iomap_base = sizeof(*t);
  t->ist[0] = (uint64_t)(g_ist_stack[index] + IST_SIZE);

  uint64_t base = (uint64_t)t;
  uint64_t limit = sizeof(*t) - 1;
  unsigned slot = 5 + 2 * index;
  g_gdt[slot] = (limit & 0xFFFF) | ((base & 0xFFFFFF) << 16) | (0x89ULL << 40) | (((limit >> 16) & 0xF) << 48) |
                (((base >> 24) & 0xFF) << 56);
  g_gdt[slot + 1] = base >> 32;
  load(index);
}

void gdt_init(void) {
  g_gdt[0] = 0;
  g_gdt[1] = 0x00AF9A000000FFFFULL;
  g_gdt[2] = 0x00CF92000000FFFFULL;
  g_gdt[3] = 0x00CFF2000000FFFFULL;
  g_gdt[4] = 0x00AFFA000000FFFFULL;
  gdt_init_cpu(0);
  arch_set_kernel_stack((uint64_t)(g_boot_stack + sizeof(g_boot_stack)));
}
