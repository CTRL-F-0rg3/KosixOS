#ifndef KOSIX_MMZONE_H
#define KOSIX_MMZONE_H

#include <stdint.h>

enum zone_type { ZONE_DMA = 0, ZONE_DMA32, ZONE_NORMAL, MAX_NR_ZONES };

#define ZONE_DMA_LIMIT (16ULL << 20)
#define ZONE_DMA32_LIMIT (4ULL << 30)

static inline enum zone_type zone_of(uint64_t phys) {
  return phys < ZONE_DMA_LIMIT ? ZONE_DMA : phys < ZONE_DMA32_LIMIT ? ZONE_DMA32 : ZONE_NORMAL;
}

#endif
