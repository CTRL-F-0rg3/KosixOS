#ifndef KOSIX_IOMMU_DEBUG_PAGEALLOC_H
#define KOSIX_IOMMU_DEBUG_PAGEALLOC_H

/* No IOMMU support yet: DMA uses physical addresses directly. */
static inline void iommu_debug_check_unmapped(const void *page, int pages) { (void)page; (void)pages; }

#endif
