#ifndef KOSIX_BITOPS_H
#define KOSIX_BITOPS_H

#include <stdbool.h>
#include <stdint.h>

#define BIT(n) (1ULL << (n))
#define BITS_PER_LONG 64
#define BIT_WORD(n) ((n) / BITS_PER_LONG)
#define BIT_MASK(n) (1ULL << ((n) % BITS_PER_LONG))
#define GENMASK(h, l) (((~0ULL) << (l)) & (~0ULL >> (63 - (h))))

static inline void set_bit(unsigned nr, volatile uint64_t *addr) {
  __atomic_or_fetch(&addr[BIT_WORD(nr)], BIT_MASK(nr), __ATOMIC_SEQ_CST);
}
static inline void clear_bit(unsigned nr, volatile uint64_t *addr) {
  __atomic_and_fetch(&addr[BIT_WORD(nr)], ~BIT_MASK(nr), __ATOMIC_SEQ_CST);
}
static inline bool test_bit(unsigned nr, const volatile uint64_t *addr) {
  return (addr[BIT_WORD(nr)] & BIT_MASK(nr)) != 0;
}
static inline bool test_and_set_bit(unsigned nr, volatile uint64_t *addr) {
  return (__atomic_fetch_or(&addr[BIT_WORD(nr)], BIT_MASK(nr), __ATOMIC_SEQ_CST) & BIT_MASK(nr)) != 0;
}
static inline unsigned ffs64(uint64_t v) { return v ? (unsigned)__builtin_ctzll(v) : 64U; }
static inline unsigned fls64(uint64_t v) { return v ? 64U - (unsigned)__builtin_clzll(v) : 0U; }
static inline unsigned popcount64(uint64_t v) { return (unsigned)__builtin_popcountll(v); }
static inline unsigned ilog2_u64(uint64_t v) { return v ? 63U - (unsigned)__builtin_clzll(v) : 0U; }

#endif
