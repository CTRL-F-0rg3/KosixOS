#include "limine.h"
#include "pmm.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

extern uintptr_t hhdm_offset;

__attribute__((used, section(".limine_requests")))
volatile struct limine_memmap_request g_limine_memmap_req = {
    .id = LIMINE_MEMMAP_REQUEST_ID,
    .revision = 0,
};

__attribute__((used, section(".limine_requests")))
volatile struct limine_hhdm_request g_limine_hhdm_req = {
    .id = LIMINE_HHDM_REQUEST_ID,
    .revision = 0,
};

bool kosix_mm_init_from_limine(void) {
  if (g_limine_memmap_req.response == NULL ||
      g_limine_hhdm_req.response == NULL) {
    return false;
  }

  struct limine_memmap_response *memmap = g_limine_memmap_req.response;
  hhdm_offset = g_limine_hhdm_req.response->offset;

  return pmm_init(memmap, hhdm_offset);
}
