#include "mm/vmm.h"
#include "mm/caps.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifndef SZ_4K
#define SZ_4K (4096ULL)
#endif
#ifndef SZ_2M
#define SZ_2M (2ULL * 1024ULL * 1024ULL)
#endif
#ifndef SZ_1G
#define SZ_1G (1024ULL * 1024ULL * 1024ULL)
#endif

static bool is_aligned(uint64_t val, uint64_t align) {
  return (val & (align - 1ULL)) == 0ULL;
}

static uint64_t pick_page_size(uint64_t virt, uint64_t phys, uint64_t rem,
                               const mm_caps_t *caps) {
  if (caps->has_1g_pages && rem >= SZ_1G && is_aligned(virt, SZ_1G) &&
      is_aligned(phys, SZ_1G)) {
    return SZ_1G;
  }
  if (caps->has_2m_pages && rem >= SZ_2M && is_aligned(virt, SZ_2M) &&
      is_aligned(phys, SZ_2M)) {
    return SZ_2M;
  }
  return SZ_4K;
}

bool vmm_map_range(uint64_t virt_addr, uint64_t phys_addr, uint64_t size,
                   uint64_t flags) {
  const mm_caps_t *caps = mm_caps_get();
  if (caps == NULL || size == 0ULL) {
    return false;
  }

  if (virt_addr > caps->max_virt_addr ||
      size - 1ULL > caps->max_virt_addr - virt_addr) {
    return false;
  }
  if (phys_addr > caps->max_phys_addr ||
      size - 1ULL > caps->max_phys_addr - phys_addr) {
    return false;
  }

  uint64_t mapped = 0ULL;
  while (mapped < size) {
    uint64_t rem = size - mapped;
    uint64_t cur_virt = virt_addr + mapped;
    uint64_t cur_phys = phys_addr + mapped;
    uint64_t step = pick_page_size(cur_virt, cur_phys, rem, caps);

    /* TODO: insert PTE/PDE/PDPTE entry for cur_virt -> cur_phys with size
     * `step` and `flags`. */
    (void)flags;

    mapped += step;
  }

  return true;
}
