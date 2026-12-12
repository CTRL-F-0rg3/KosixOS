#ifndef KOSIX_PERCPU_REFCOUNT_H
#define KOSIX_PERCPU_REFCOUNT_H

#include "atomic.h"

/* One CPU: a plain atomic counter is enough. */
struct percpu_ref {
  atomic64_t count;
  void (*release)(struct percpu_ref *ref);
};

static inline void percpu_ref_get(struct percpu_ref *r) { atomic64_inc(&r->count); }
static inline void percpu_ref_put(struct percpu_ref *r) {
  if (atomic64_add_return(&r->count, -1) == 0 && r->release) r->release(r);
}

#endif
