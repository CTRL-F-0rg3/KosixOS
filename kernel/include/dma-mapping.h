#ifndef KOSIX_DMA_MAPPING_H
#define KOSIX_DMA_MAPPING_H

#include "mm/vmm.h"
#include "pmm.h"

typedef uint64_t dma_addr_t;

/* Physically contiguous, zeroed and reachable through the HHDM. */
static inline void *dma_alloc_coherent(uint64_t size, dma_addr_t *handle) {
  uint64_t pages = (size + 4095) / 4096;
  uint64_t phys = pmm_alloc_pages_zeroed(pages);
  *handle = phys;
  return phys ? phys_to_virt(phys) : (void *)0;
}

static inline void dma_free_coherent(uint64_t size, dma_addr_t handle) {
  if (handle) pmm_free_pages(handle, (size + 4095) / 4096);
}

#endif
