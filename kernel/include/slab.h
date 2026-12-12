#ifndef KOSIX_SLAB_H
#define KOSIX_SLAB_H

#include <stddef.h>

/* Kernel heap (src/lib/kmalloc.c): small power-of-two buckets plus page runs. */
void *kmalloc(size_t size);
void *kzalloc(size_t size);
void kfree(void *ptr);

#endif
