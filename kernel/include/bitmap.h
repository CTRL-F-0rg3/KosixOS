#ifndef KOSIX_BITMAP_H
#define KOSIX_BITMAP_H

#include "bitops.h"
#include <stddef.h>

#define BITS_TO_LONGS(n) (((n) + 63) / 64)
#define DECLARE_BITMAP(name, bits) uint64_t name[BITS_TO_LONGS(bits)]

static inline void bitmap_zero(uint64_t *map, unsigned bits) {
  for (unsigned i = 0; i < BITS_TO_LONGS(bits); i++) map[i] = 0;
}

/* Returns the first set bit or `bits` when the map is empty. */
static inline unsigned bitmap_find_first(const uint64_t *map, unsigned bits) {
  for (unsigned i = 0; i < BITS_TO_LONGS(bits); i++) {
    if (map[i] != 0) {
      unsigned bit = i * 64 + ffs64(map[i]);
      return bit < bits ? bit : bits;
    }
  }
  return bits;
}

static inline bool bitmap_empty(const uint64_t *map, unsigned bits) { return bitmap_find_first(map, bits) == bits; }

#endif
