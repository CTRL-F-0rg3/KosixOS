#ifndef KOSIX_BIT_SPINLOCK_H
#define KOSIX_BIT_SPINLOCK_H

#include "bitops.h"

static inline void bit_spin_lock(unsigned nr, volatile uint64_t *addr) {
  while (test_and_set_bit(nr, addr)) __asm__ volatile("pause");
}

static inline void bit_spin_unlock(unsigned nr, volatile uint64_t *addr) { clear_bit(nr, addr); }

#endif
