#ifndef KOSIX_MM_PMM_H
#define KOSIX_MM_PMM_H

#include "limine.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

bool pmm_init(struct limine_memmap_response *memmap, uint64_t hhdm_offset);

uint64_t pmm_alloc_page(void);
void pmm_free_page(uint64_t phys_addr);

uint64_t pmm_alloc_pages(uint64_t count);
void pmm_free_pages(uint64_t phys_addr, uint64_t count);

uint64_t pmm_free_bytes(void);
uint64_t pmm_used_bytes(void);
uint64_t pmm_reserved_bytes(void);

#ifdef __cplusplus
}
#endif

#endif /* KOSIX_MM_PMM_H */
