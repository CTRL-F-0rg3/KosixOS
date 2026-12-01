#ifndef KOSIX_MM_CAPS_H
#define KOSIX_MM_CAPS_H

#include <stdbool.h>
#include <stdint.h>

#ifndef SZ_4K
#define SZ_4K   0x1000ULL
#endif
#ifndef SZ_2M
#define SZ_2M   0x200000ULL
#endif
#ifndef SZ_1G
#define SZ_1G   0x40000000ULL
#endif

typedef struct {
    bool has_1g_pages;
    bool has_2m_pages;
    uint64_t max_virt_addr;
    uint64_t max_phys_addr;
} mm_caps_t;

const mm_caps_t *mm_caps_get(void);

#endif
