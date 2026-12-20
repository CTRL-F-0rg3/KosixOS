#include "arch.h"
#include "console.h"
#include "kstring.h"

#define CR0_MP (1ULL << 1)
#define CR0_EM (1ULL << 2)
#define CR0_TS (1ULL << 3)
#define CR0_NE (1ULL << 5)
#define CR4_OSFXSR (1ULL << 9)
#define CR4_OSXMMEXCPT (1ULL << 10)
#define CR4_OSXSAVE (1ULL << 18)
#define CPUID1_XSAVE (1U << 26)

#define XCR0_X87_SSE 0x03ULL
#define XCR0_AVX 0x04ULL
#define XCR0_AVX512 0xE0ULL /* opmask, upper ZMM0-15, ZMM16-31 */
#define XSAVE_HEADER 512
#define MXCSR_OFFSET 24
#define LEGACY_SIZE 512

/* With XSAVE the state carries AVX and AVX-512 registers; without it only
   the legacy x87/SSE area (fxsave). Every CPU gets the same XCR0. */
static uint8_t g_template[FPU_STATE_MAX] __attribute__((aligned(64)));
static uint64_t g_xcr0;
static uint32_t g_size = LEGACY_SIZE;

static void cpuid(uint32_t leaf, uint32_t sub, uint32_t r[4]) {
  __asm__ volatile("cpuid" : "=a"(r[0]), "=b"(r[1]), "=c"(r[2]), "=d"(r[3]) : "a"(leaf), "c"(sub));
}

static void xsetbv(uint64_t value) {
  __asm__ volatile("xsetbv" : : "c"(0), "a"((uint32_t)value), "d"((uint32_t)(value >> 32)));
}

/* x87 + SSE always, AVX when the CPU has it, AVX-512 only on top of AVX
   and only with all three of its components. */
static uint64_t wanted_xcr0(void) {
  uint32_t r[4];
  cpuid(1, 0, r);
  if (!(r[2] & CPUID1_XSAVE)) return 0;
  cpuid(0xD, 0, r);
  uint64_t supported = r[0] | (uint64_t)r[3] << 32;
  uint64_t xcr0 = XCR0_X87_SSE;
  if (supported & XCR0_AVX) {
    xcr0 |= XCR0_AVX;
    if ((supported & XCR0_AVX512) == XCR0_AVX512) xcr0 |= XCR0_AVX512;
  }
  return xcr0;
}

static uint32_t xsave_size(void) {
  uint32_t r[4];
  cpuid(0xD, 0, r);
  return r[1];
}

void fpu_init(void) {
  g_xcr0 = wanted_xcr0();
  fpu_cpu_init();
  if (g_xcr0) {
    g_size = xsave_size();
    if (g_size > FPU_STATE_MAX) {
      g_xcr0 &= ~XCR0_AVX512;
      fpu_cpu_init();
      g_size = xsave_size();
    }
  }
  fpu_save(g_template);
  if (g_xcr0) {
    kprintf("[fpu] xsave: AVX %s, AVX-512 %s, %u B stanu\n", g_xcr0 & XCR0_AVX ? "tak" : "nie", g_xcr0 & XCR0_AVX512 ? "tak" : "nie", g_size);
  } else {
    kprintf("[fpu] fxsave (brak XSAVE): tylko SSE\n");
  }
}

void fpu_cpu_init(void) {
  uint64_t cr0, cr4;
  __asm__ volatile("mov %%cr0, %0" : "=r"(cr0));
  cr0 = (cr0 & ~(CR0_EM | CR0_TS)) | CR0_MP | CR0_NE;
  __asm__ volatile("mov %0, %%cr0" : : "r"(cr0));
  __asm__ volatile("mov %%cr4, %0" : "=r"(cr4));
  cr4 |= CR4_OSFXSR | CR4_OSXMMEXCPT;
  if (g_xcr0) cr4 |= CR4_OSXSAVE;
  __asm__ volatile("mov %0, %%cr4" : : "r"(cr4));
  if (g_xcr0) xsetbv(g_xcr0);
  uint32_t mxcsr = 0x1F80;
  __asm__ volatile("fninit; ldmxcsr %0" : : "m"(mxcsr));
}

uint32_t fpu_state_size(void) { return g_size; }

void fpu_reset(uint8_t *state) {
  memcpy(state, g_template, g_size);
}

void fpu_save(uint8_t *state) {
  if (g_xcr0) {
    __asm__ volatile("xsave64 (%0)" : : "r"(state), "a"(~0U), "d"(~0U) : "memory");
  } else {
    __asm__ volatile("fxsave64 (%0)" : : "r"(state) : "memory");
  }
}

void fpu_restore(const uint8_t *state) {
  if (g_xcr0) {
    __asm__ volatile("xrstor64 (%0)" : : "r"(state), "a"(~0U), "d"(~0U) : "memory");
  } else {
    __asm__ volatile("fxrstor64 (%0)" : : "r"(state) : "memory");
  }
}

/* State that came back from user memory: bits xrstor would fault on are
   cleared (reserved MXCSR bits, unknown components, compacted format). */
void fpu_sanitize(uint8_t *state) {
  *(uint32_t *)(state + MXCSR_OFFSET) &= 0xFFFF;
  if (!g_xcr0) return;
  uint64_t *header = (uint64_t *)(state + XSAVE_HEADER);
  header[0] &= g_xcr0;
  for (int i = 1; i < 8; i++) header[i] = 0;
}
