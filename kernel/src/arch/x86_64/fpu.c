#include "arch.h"
#include "kstring.h"

#define CR0_MP (1ULL << 1)
#define CR0_EM (1ULL << 2)
#define CR0_TS (1ULL << 3)
#define CR0_NE (1ULL << 5)
#define CR4_OSFXSR (1ULL << 9)
#define CR4_OSXMMEXCPT (1ULL << 10)

static uint8_t g_template[FPU_STATE_SIZE] __attribute__((aligned(16)));

void fpu_init(void) {
  fpu_cpu_init();
  fpu_save(g_template);
}

void fpu_cpu_init(void) {
  uint64_t cr0, cr4;
  __asm__ volatile("mov %%cr0, %0" : "=r"(cr0));
  cr0 = (cr0 & ~(CR0_EM | CR0_TS)) | CR0_MP | CR0_NE;
  __asm__ volatile("mov %0, %%cr0" : : "r"(cr0));
  __asm__ volatile("mov %%cr4, %0" : "=r"(cr4));
  cr4 |= CR4_OSFXSR | CR4_OSXMMEXCPT;
  __asm__ volatile("mov %0, %%cr4" : : "r"(cr4));
  uint32_t mxcsr = 0x1F80;
  __asm__ volatile("fninit; ldmxcsr %0" : : "m"(mxcsr));
}

void fpu_reset(uint8_t *state) {
  memcpy(state, g_template, FPU_STATE_SIZE);
}

void fpu_save(uint8_t *state) {
  __asm__ volatile("fxsave64 (%0)" : : "r"(state) : "memory");
}

void fpu_restore(const uint8_t *state) {
  __asm__ volatile("fxrstor64 (%0)" : : "r"(state) : "memory");
}
