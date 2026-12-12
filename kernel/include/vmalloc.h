#ifndef KOSIX_VMALLOC_H
#define KOSIX_VMALLOC_H

#include "slab.h"

/* Without a separate vmalloc area, large allocations come from kmalloc page runs. */
static inline void *vmalloc(size_t size) { return kmalloc(size); }
static inline void *vzalloc(size_t size) { return kzalloc(size); }
static inline void vfree(void *p) { kfree(p); }

#endif
