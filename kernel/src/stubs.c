#include "kerr.h"
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

uintptr_t hhdm_offset = 0;

bool kosix_mm_init_from_limine(void);
bool vmm_map_range(uint64_t virt_addr, uint64_t phys_addr, uint64_t size, uint64_t flags);

void *memset(void *dst, int val, size_t n) {
  uint8_t *p = (uint8_t *)dst;
  for (size_t i = 0; i < n; i++) {
    p[i] = (uint8_t)val;
  }
  return dst;
}

int vmm_map_user(uintptr_t va, uintptr_t pa, uint32_t flags) {
  return vmm_map_range((uint64_t)va, (uint64_t)pa, 4096ULL, (uint64_t)flags) ? 0 : -1;
}

void tss_set_rsp0(uint64_t rsp0) {
  (void)rsp0;
}

kret_t sys_exit(uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3, uint64_t a4, uint64_t a5) {
  (void)a0; (void)a1; (void)a2; (void)a3; (void)a4; (void)a5;
  return 0;
}

kret_t sys_yield(uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3, uint64_t a4, uint64_t a5) {
  (void)a0; (void)a1; (void)a2; (void)a3; (void)a4; (void)a5;
  return 0;
}

kret_t sys_debug_write(uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3, uint64_t a4, uint64_t a5) {
  (void)a0; (void)a1; (void)a2; (void)a3; (void)a4; (void)a5;
  return 0;
}

kret_t sys_vm_map(uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3, uint64_t a4, uint64_t a5) {
  (void)a0; (void)a1; (void)a2; (void)a3; (void)a4; (void)a5;
  return (kret_t)-1;
}
