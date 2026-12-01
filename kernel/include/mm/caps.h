#ifdef KOSIX_MM_CAPS_H
#define KOSIX_MM_CAPS_H

#include <stdboot.h>
#include <stdint.h>

typedef struct {
  uint8_t virt_addr_bits;
  uint8_t phys_addr_bits;
  uint64_t max_virt_addr;
  uint64_t max_phys_addr;
  bool      has_2m_pages;
  bool      has_1g_pages;
}mm_caps_t ;
// x86_64
void arch_mm_probe_caps(mm_caps_t *caps);

// init and normalize a cpu 
const mm_caps_t *mm_caps_init(void);
const mm_caps_t *mm_caps_get(void);

#endif


