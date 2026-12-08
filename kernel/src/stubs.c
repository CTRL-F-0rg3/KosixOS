#include <stddef.h>
#include <stdint.h>

uintptr_t hhdm_offset = 0;

void *memset(void *dst, int val, size_t n) {
  uint8_t *p = (uint8_t *)dst;
  for (size_t i = 0; i < n; i++) {
    p[i] = (uint8_t)val;
  }
  return dst;
}

void tss_set_rsp0(uint64_t rsp0) {
  extern void arch_set_kernel_stack(uint64_t top);
  arch_set_kernel_stack(rsp0);
}
