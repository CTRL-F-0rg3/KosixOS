#ifndef KOSIX_MEMREMAP_H
#define KOSIX_MEMREMAP_H

#include "mm/vmm.h"

#define MEMREMAP_WB 1U
#define MEMREMAP_WC 2U

static inline void *memremap(uint64_t phys, uint64_t size, unsigned flags) {
  (void)flags;
  return vmm_map_mmio(phys, size);
}

#endif
