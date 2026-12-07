#ifndef KOSIX_MM_API_H
#define KOSIX_MM_API_H

#include "types.h"

void *kmalloc_sched(size_t size);
void kfree_sched(void *ptr);

#endif /* KOSIX_MM_API_H */
