#include "mm/caps.h"

static const mm_caps_t x86_64_caps = {
    .has_1g_pages = false,
    .has_2m_pages = true,
    .max_virt_addr = (1ULL << 48) - 1ULL,
    .max_phys_addr = (1ULL << 40) - 1ULL,
};

const mm_caps_t *mm_caps_get(void) { return &x86_64_caps; }
