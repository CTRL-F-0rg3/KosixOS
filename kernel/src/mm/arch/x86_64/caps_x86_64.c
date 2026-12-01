#include "mm/caps.h"

static mm_caps_t x86_64_caps = {
    .has_1g_pages = false,
    .has_2m_pages = true,
    .max_virt_addr = (1ULL << 48) - 1,
    .max_phys_addr = (1ULL << 40) - 1,
};

const mm_caps_t *mm_caps_get(void) {
    return &x86_64_caps;
}
