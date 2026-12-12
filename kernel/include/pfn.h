#ifndef KOSIX_PFN_H
#define KOSIX_PFN_H

#include <stdint.h>

#define PAGE_SHIFT 12
#define PFN_PHYS(pfn) ((uint64_t)(pfn) << PAGE_SHIFT)
#define PHYS_PFN(phys) ((uint64_t)(phys) >> PAGE_SHIFT)
#define PFN_UP(x) (((x) + 4095ULL) >> PAGE_SHIFT)
#define PFN_DOWN(x) ((x) >> PAGE_SHIFT)

#endif
