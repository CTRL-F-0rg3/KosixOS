#ifndef KOSIX_SPINLOCK_H
#define KOSIX_SPINLOCK_H

#include <stdint.h>

/*
 * Kernel runs on the bootstrap CPU only, so a lock also has to keep
 * interrupts away: spin_lock_irqsave() disables them for the critical section.
 */
typedef struct spinlock {
  volatile uint32_t locked;
} spinlock_t;

#define SPINLOCK_INIT {0}

static inline void spin_lock(spinlock_t *l) {
  while (__atomic_exchange_n(&l->locked, 1U, __ATOMIC_ACQUIRE) != 0) {
    while (l->locked) __asm__ volatile("pause");
  }
}

static inline void spin_unlock(spinlock_t *l) { __atomic_store_n(&l->locked, 0U, __ATOMIC_RELEASE); }

static inline uint64_t spin_lock_irqsave(spinlock_t *l) {
  uint64_t flags;
  __asm__ volatile("pushfq; popq %0; cli" : "=r"(flags) : : "memory");
  spin_lock(l);
  return flags;
}

static inline void spin_unlock_irqrestore(spinlock_t *l, uint64_t flags) {
  spin_unlock(l);
  __asm__ volatile("pushq %0; popfq" : : "r"(flags) : "memory", "cc");
}

#endif
