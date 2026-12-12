#ifndef KOSIX_ATOMIC_H
#define KOSIX_ATOMIC_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
  volatile int32_t counter;
} atomic_t;

typedef struct {
  volatile int64_t counter;
} atomic64_t;

#define ATOMIC_INIT(v) {(v)}

static inline int32_t atomic_read(const atomic_t *a) { return __atomic_load_n(&a->counter, __ATOMIC_SEQ_CST); }
static inline void atomic_set(atomic_t *a, int32_t v) { __atomic_store_n(&a->counter, v, __ATOMIC_SEQ_CST); }
static inline int32_t atomic_add_return(atomic_t *a, int32_t v) { return __atomic_add_fetch(&a->counter, v, __ATOMIC_SEQ_CST); }
static inline int32_t atomic_sub_return(atomic_t *a, int32_t v) { return __atomic_sub_fetch(&a->counter, v, __ATOMIC_SEQ_CST); }
static inline void atomic_inc(atomic_t *a) { atomic_add_return(a, 1); }
static inline void atomic_dec(atomic_t *a) { atomic_sub_return(a, 1); }
static inline bool atomic_dec_and_test(atomic_t *a) { return atomic_sub_return(a, 1) == 0; }
static inline bool atomic_cmpxchg(atomic_t *a, int32_t old, int32_t new_value) {
  return __atomic_compare_exchange_n(&a->counter, &old, new_value, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
}
static inline int32_t atomic_xchg(atomic_t *a, int32_t v) { return __atomic_exchange_n(&a->counter, v, __ATOMIC_SEQ_CST); }

static inline int64_t atomic64_read(const atomic64_t *a) { return __atomic_load_n(&a->counter, __ATOMIC_SEQ_CST); }
static inline void atomic64_set(atomic64_t *a, int64_t v) { __atomic_store_n(&a->counter, v, __ATOMIC_SEQ_CST); }
static inline int64_t atomic64_add_return(atomic64_t *a, int64_t v) { return __atomic_add_fetch(&a->counter, v, __ATOMIC_SEQ_CST); }
static inline void atomic64_inc(atomic64_t *a) { atomic64_add_return(a, 1); }

#define smp_mb() __atomic_thread_fence(__ATOMIC_SEQ_CST)
#define smp_rmb() __atomic_thread_fence(__ATOMIC_ACQUIRE)
#define smp_wmb() __atomic_thread_fence(__ATOMIC_RELEASE)

#endif
