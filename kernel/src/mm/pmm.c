#include<stddef.h>
#include "pmm.h"
#include <stdbool.h>
#include <stdint.h>

#ifndef PAGE_SIZE
#define PAGE_SIZE 4096ULL
#endif

#define ALIGN_UP(val, align) (((val) + ((align) - 1ULL)) & ~((align) - 1ULL))
#define ALIGN_DOWN(val, align) ((val) & ~((align) - 1ULL))

    typedef struct {
  uint8_t *bits;
  uint64_t total_pages;
  uint64_t bitmap_bytes;
  uint64_t free_pages;
  uint64_t used_pages;
  uint64_t reserved_pages;
  uint64_t search_hint;
} pmm_state_t;

static pmm_state_t g_pmm = {0};

static inline uint64_t addr_to_page(uint64_t phys) { return phys / PAGE_SIZE; }

static inline uint64_t page_to_addr(uint64_t page) { return page * PAGE_SIZE; }

static inline bool bit_is_set(const pmm_state_t *pmm, uint64_t page) {
  if (page >= pmm->total_pages) {
    return true;
  }
  uint8_t mask = (uint8_t)(1U << (page % 8ULL));
  return (pmm->bits[page / 8ULL] & mask) != 0U;
}

static inline void bit_set(pmm_state_t *pmm, uint64_t page) {
  if (page >= pmm->total_pages) {
    return;
  }
  uint8_t mask = (uint8_t)(1U << (page % 8ULL));
  pmm->bits[page / 8ULL] |= mask;
}

static inline void bit_clear(pmm_state_t *pmm, uint64_t page) {
  if (page >= pmm->total_pages) {
    return;
  }
  uint8_t mask = (uint8_t)(1U << (page % 8ULL));
  pmm->bits[page / 8ULL] &= (uint8_t)(~mask);
}

static void set_range_occupied(pmm_state_t *pmm, uint64_t start_page,
                               uint64_t count, bool reserved) {
  if (count == 0ULL || start_page >= pmm->total_pages) {
    return;
  }
  uint64_t end_page = start_page + count;
  if (end_page > pmm->total_pages) {
    end_page = pmm->total_pages;
  }

  for (uint64_t p = start_page; p < end_page; p++) {
    if (!bit_is_set(pmm, p)) {
      bit_set(pmm, p);
      if (pmm->free_pages > 0ULL) {
        pmm->free_pages--;
      }
      if (reserved) {
        pmm->reserved_pages++;
      } else {
        pmm->used_pages++;
      }
    }
  }
}

static void set_range_free(pmm_state_t *pmm, uint64_t start_page,
                           uint64_t count) {
  if (count == 0ULL || start_page >= pmm->total_pages) {
    return;
  }
  uint64_t end_page = start_page + count;
  if (end_page > pmm->total_pages) {
    end_page = pmm->total_pages;
  }

  for (uint64_t p = start_page; p < end_page; p++) {
    if (bit_is_set(pmm, p)) {
      bit_clear(pmm, p);
      pmm->free_pages++;
      if (pmm->used_pages > 0ULL) {
        pmm->used_pages--;
      }
    }
  }

  if (start_page < pmm->search_hint) {
    pmm->search_hint = start_page;
  }
}

bool pmm_init(struct limine_memmap_response *memmap, uint64_t hhdm_offset) {
  if (memmap == NULL || memmap->entry_count == 0ULL) {
    return false;
  }

  uint64_t highest_end = 0ULL;
  for (uint64_t i = 0ULL; i < memmap->entry_count; i++) {
    const struct limine_memmap_entry *e = memmap->entries[i];
    if (e == NULL || e->length == 0ULL) {
      continue;
    }
    uint64_t end = ALIGN_UP(e->base + e->length, PAGE_SIZE);
    if (end > highest_end) {
      highest_end = end;
    }
  }

  if (highest_end == 0ULL) {
    return false;
  }

  uint64_t total_pages = highest_end / PAGE_SIZE;
  uint64_t bitmap_bytes = (total_pages + 7ULL) / 8ULL;
  uint64_t bitmap_pages = ALIGN_UP(bitmap_bytes, PAGE_SIZE) / PAGE_SIZE;

  uint64_t bitmap_phys = 0ULL;
  bool found_spot = false;

  for (uint64_t i = 0ULL; i < memmap->entry_count; i++) {
    const struct limine_memmap_entry *e = memmap->entries[i];
    if (e == NULL || e->type != LIMINE_MEMMAP_USABLE) {
      continue;
    }

    uint64_t start = ALIGN_UP(e->base, PAGE_SIZE);
    uint64_t end = ALIGN_DOWN(e->base + e->length, PAGE_SIZE);
    if (start == 0ULL) {
      start = PAGE_SIZE;
    }

    if (end > start && (end - start) >= bitmap_pages * PAGE_SIZE) {
      bitmap_phys = start;
      found_spot = true;
      break;
    }
  }

  if (!found_spot) {
    return false;
  }

  g_pmm.bits = (uint8_t *)(bitmap_phys + hhdm_offset);
  g_pmm.total_pages = total_pages;
  g_pmm.bitmap_bytes = bitmap_bytes;
  g_pmm.free_pages = 0ULL;
  g_pmm.used_pages = 0ULL;
  g_pmm.reserved_pages = total_pages;
  g_pmm.search_hint = addr_to_page(bitmap_phys) + bitmap_pages;

  for (uint64_t b = 0ULL; b < bitmap_bytes; b++) {
    g_pmm.bits[b] = 0xFFU;
  }

  for (uint64_t i = 0ULL; i < memmap->entry_count; i++) {
    const struct limine_memmap_entry *e = memmap->entries[i];
    if (e == NULL || e->type != LIMINE_MEMMAP_USABLE) {
      continue;
    }

    uint64_t start = ALIGN_UP(e->base, PAGE_SIZE);
    uint64_t end = ALIGN_DOWN(e->base + e->length, PAGE_SIZE);
    if (start == 0ULL) {
      start = PAGE_SIZE;
    }

    if (end > start) {
      uint64_t p_start = addr_to_page(start);
      uint64_t count = (end - start) / PAGE_SIZE;
      for (uint64_t p = p_start; p < p_start + count; p++) {
        if (bit_is_set(&g_pmm, p)) {
          bit_clear(&g_pmm, p);
          g_pmm.free_pages++;
          if (g_pmm.reserved_pages > 0ULL) {
            g_pmm.reserved_pages--;
          }
        }
      }
    }
  }

  set_range_occupied(&g_pmm, addr_to_page(bitmap_phys), bitmap_pages, true);
  return true;
}

uint64_t pmm_alloc_pages(uint64_t count) {
  if (count == 0ULL || count > g_pmm.free_pages || g_pmm.total_pages == 0ULL) {
    return 0ULL;
  }

  for (int pass = 0; pass < 2; pass++) {
    uint64_t start = (pass == 0) ? g_pmm.search_hint : 1ULL;
    uint64_t end = (pass == 0) ? g_pmm.total_pages : g_pmm.search_hint;
    uint64_t run_start = 0ULL;
    uint64_t run_len = 0ULL;

    for (uint64_t p = start; p < end; p++) {
      if (!bit_is_set(&g_pmm, p)) {
        if (run_len == 0ULL) {
          run_start = p;
        }
        run_len++;
        if (run_len == count) {
          set_range_occupied(&g_pmm, run_start, count, false);
          g_pmm.search_hint = run_start + count;
          if (g_pmm.search_hint >= g_pmm.total_pages) {
            g_pmm.search_hint = 1ULL;
          }
          return page_to_addr(run_start);
        }
      } else {
        run_len = 0ULL;
      }
    }
  }

  return 0ULL;
}

void pmm_free_pages(uint64_t phys_addr, uint64_t count) {
  if (phys_addr == 0ULL || count == 0ULL) {
    return;
  }
  set_range_free(&g_pmm, addr_to_page(ALIGN_DOWN(phys_addr, PAGE_SIZE)), count);
}

uint64_t pmm_alloc_page(void) { return pmm_alloc_pages(1ULL); }

void pmm_free_page(uint64_t phys_addr) { pmm_free_pages(phys_addr, 1ULL); }

uint64_t pmm_free_bytes(void) { return g_pmm.free_pages * PAGE_SIZE; }

uint64_t pmm_used_bytes(void) { return g_pmm.used_pages * PAGE_SIZE; }
