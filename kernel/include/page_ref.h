#ifndef KOSIX_PAGE_REF_H
#define KOSIX_PAGE_REF_H

#include "atomic.h"

struct page_ref {
  atomic_t count;
};

static inline void page_ref_inc(struct page_ref *r) { atomic_inc(&r->count); }
static inline bool page_ref_dec_and_test(struct page_ref *r) { return atomic_dec_and_test(&r->count); }

#endif
