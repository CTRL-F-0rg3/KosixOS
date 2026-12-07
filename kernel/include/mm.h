#ifndef KOSIX_MM_H
#define KOSIX_MM_H

#include "types.h"

struct mm_struct {
	unsigned long total_vm;
	unsigned long rss;
};

#endif /* KOSIX_MM_H */
