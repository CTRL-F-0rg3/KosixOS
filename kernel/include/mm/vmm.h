#ifdef KOSIX_MM_VMM_H
#define KOSIX_MM_VMM_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define PAGE_SIZE_4K (4096ULL)
#define PAGE_SIZE_2M (2ULL * 1024ULL * 1024ULL)
#define PAGE_SIZE_1G (1024ULL * 1024ULL * 1024ULL)

enum {
    VMM_READ    = 1ULL << 0,
    VMM_WRITE   = 1ULL << 1,
    VMM_EXEC    = 1ULL << 2,
    VMM_USER    = 1ULL << 3,
    VMM_NOCACHE = 1ULL << 4,
    VMM_HUGE_2M = 1ULL << 5,
    VMM_HUGE_1G = 1ULL << 6,
};

typedef struct{
    uint64_t hhdm_offset;
    uint8_t  phys_addr_bits;
    uint8_t  virt_addr_bits;
    bool     paging_5level;
} vmm_config_t;

void vmm_init(const vmm_config_t *cfg);
bool vmm_map_range(uint64_t virt_addr, uint64_t phys_addr, uint64_t size, uint64_t flags);
bool vmm_unmap_range(uint64_t virt_addr, uint64_t size);

#endif
