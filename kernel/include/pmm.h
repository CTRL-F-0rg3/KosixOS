#ifndef PMM_H
#define PMM_H

#include <limine.h>
#include <stdbool.h>
#include <stdint.h>

#ifndef PAGE_SIZE
#define PAGE_SIZE 4096ULL
#endif

/* Returns false if the memory map is unusable or no room for the bitmap. */
bool pmm_init(const struct limine_memmap_response *memmap,
              uint64_t hhdm_offset);

/* Physical address of the first page, or 0 on failure (page 0 is never handed
 * out). */
uint64_t pmm_alloc_page(void);
uint64_t pmm_alloc_pages(uint64_t count); /* physically contiguous */
uint64_t
pmm_alloc_pages_zeroed(uint64_t count); /* same, memset to 0 via HHDM */

void pmm_free_page(uint64_t phys_addr);
void pmm_free_pages(uint64_t phys_addr, uint64_t count);

uint64_t pmm_total_bytes(void);
uint64_t pmm_free_bytes(void);
uint64_t pmm_used_bytes(void);

bool pmm_self_test(void);

#endif
