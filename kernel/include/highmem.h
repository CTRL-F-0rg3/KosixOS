#ifndef KOSIX_HIGHMEM_H
#define KOSIX_HIGHMEM_H

struct page;
static inline void *kmap_local_page(struct page *page) { return (void *)page; }
static inline void kunmap_local(const void *vaddr) { (void)vaddr; }

#endif /* KOSIX_HIGHMEM_H */
