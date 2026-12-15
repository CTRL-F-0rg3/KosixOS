#include "pmm.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#include "x86.h"

#define ALIGN_UP(val, align) (((val) + ((align) - 1ULL)) & ~((align) - 1ULL))
#define ALIGN_DOWN(val, align) ((val) & ~((align) - 1ULL))

typedef struct {
  uint8_t *bits; /* 1 = occupied/reserved, 0 = free */
  uint64_t hhdm;
  uint64_t total_pages;
  uint64_t usable_pages;
  uint64_t free_pages;
  uint64_t used_pages; /* pages handed out by pmm_alloc_* */
  uint64_t search_hint;
} pmm_state_t;

static pmm_state_t g_pmm;

static inline uint64_t addr_to_page(uint64_t phys) { return phys / PAGE_SIZE; }
static inline uint64_t page_to_addr(uint64_t page) { return page * PAGE_SIZE; }

static inline bool bit_is_set(uint64_t page) {
  if (page >= g_pmm.total_pages) {
    return true; /* out of range counts as occupied */
  }
  return (g_pmm.bits[page / 8] >> (page % 8)) & 1U;
}

static inline void bit_set(uint64_t page) {
  g_pmm.bits[page / 8] |= (uint8_t)(1U << (page % 8));
}

static inline void bit_clear(uint64_t page) {
  g_pmm.bits[page / 8] &= (uint8_t)~(1U << (page % 8));
}

/* Clamps [start, start + count) to the managed range; returns page count. */
static uint64_t clamp_range(uint64_t start, uint64_t count) {
  if (count == 0 || start >= g_pmm.total_pages) {
    return 0;
  }
  uint64_t room = g_pmm.total_pages - start;
  return count > room ? room : count;
}

/* Returns the number of pages whose state actually changed. */
static uint64_t range_occupy(uint64_t start, uint64_t count) {
  count = clamp_range(start, count);
  uint64_t changed = 0;
  for (uint64_t p = start; p < start + count; p++) {
    if (!bit_is_set(p)) {
      bit_set(p);
      changed++;
    }
  }
  g_pmm.free_pages -= changed;
  return changed;
}

static uint64_t range_release(uint64_t start, uint64_t count) {
  count = clamp_range(start, count);
  uint64_t changed = 0;
  for (uint64_t p = start; p < start + count; p++) {
    if (bit_is_set(p)) {
      bit_clear(p);
      changed++;
    }
  }
  g_pmm.free_pages += changed;
  if (changed != 0 && start < g_pmm.search_hint) {
    g_pmm.search_hint = start;
  }
  return changed;
}

bool pmm_init(const struct limine_memmap_response *memmap,
              uint64_t hhdm_offset) {
  if (memmap == NULL || memmap->entry_count == 0) {
    return false;
  }

  /* Size the bitmap by the highest usable address only, so MMIO holes at the
     top of the address space don't inflate it. */
  uint64_t highest_end = 0;
  for (uint64_t i = 0; i < memmap->entry_count; i++) {
    const struct limine_memmap_entry *e = memmap->entries[i];
    if (e == NULL || e->type != LIMINE_MEMMAP_USABLE || e->length == 0) {
      continue;
    }
    uint64_t end = ALIGN_DOWN(e->base + e->length, PAGE_SIZE);
    if (end > highest_end) {
      highest_end = end;
    }
  }
  if (highest_end == 0) {
    return false;
  }

  uint64_t total_pages = highest_end / PAGE_SIZE;
  uint64_t bitmap_bytes = (total_pages + 7) / 8;
  uint64_t bitmap_pages = ALIGN_UP(bitmap_bytes, PAGE_SIZE) / PAGE_SIZE;

  /* Place the bitmap in the first usable region that is large enough. */
  uint64_t bitmap_phys = 0;
  bool found = false;
  for (uint64_t i = 0; i < memmap->entry_count && !found; i++) {
    const struct limine_memmap_entry *e = memmap->entries[i];
    if (e == NULL || e->type != LIMINE_MEMMAP_USABLE) {
      continue;
    }
    uint64_t start = ALIGN_UP(e->base, PAGE_SIZE);
    uint64_t end = ALIGN_DOWN(e->base + e->length, PAGE_SIZE);
    if (start == 0) {
      start = PAGE_SIZE; /* never use page 0 */
    }
    if (end > start && (end - start) / PAGE_SIZE >= bitmap_pages) {
      bitmap_phys = start;
      found = true;
    }
  }
  if (!found) {
    return false;
  }

  g_pmm.bits = (uint8_t *)(bitmap_phys + hhdm_offset);
  g_pmm.hhdm = hhdm_offset;
  g_pmm.total_pages = total_pages;
  g_pmm.free_pages = 0;
  g_pmm.used_pages = 0;
  g_pmm.search_hint = 1;

  /* Everything starts occupied; then free the usable regions. */
  memset(g_pmm.bits, 0xFF, bitmap_pages * PAGE_SIZE);

  for (uint64_t i = 0; i < memmap->entry_count; i++) {
    const struct limine_memmap_entry *e = memmap->entries[i];
    if (e == NULL || e->type != LIMINE_MEMMAP_USABLE) {
      continue;
    }
    uint64_t start = ALIGN_UP(e->base, PAGE_SIZE);
    uint64_t end = ALIGN_DOWN(e->base + e->length, PAGE_SIZE);
    if (start == 0) {
      start = PAGE_SIZE;
    }
    if (end > start) {
      range_release(addr_to_page(start), (end - start) / PAGE_SIZE);
    }
  }

  g_pmm.usable_pages = g_pmm.free_pages;

  /* The bitmap lives in usable memory, so take it back out. */
  range_occupy(addr_to_page(bitmap_phys), bitmap_pages);
  g_pmm.search_hint = addr_to_page(bitmap_phys) + bitmap_pages;
  if (g_pmm.search_hint >= g_pmm.total_pages) {
    g_pmm.search_hint = 1;
  }
  return true;
}

static uint64_t alloc_pages_unlocked(uint64_t count) {
  if (count == 0 || count > g_pmm.free_pages) {
    return 0;
  }

  /* Pass 0: hint..end. Pass 1: 1..hint (+ overlap so runs crossing the hint
     are not missed). */
  for (int pass = 0; pass < 2; pass++) {
    uint64_t start = (pass == 0) ? g_pmm.search_hint : 1;
    uint64_t end = g_pmm.total_pages;
    if (pass == 1) {
      uint64_t limit = g_pmm.search_hint + count - 1;
      if (limit < end) {
        end = limit;
      }
    }

    uint64_t run_start = 0;
    uint64_t run_len = 0;
    for (uint64_t p = start; p < end;) {
      /* Fast path: skip fully occupied bytes. */
      if ((p % 8) == 0 && g_pmm.bits[p / 8] == 0xFF) {
        run_len = 0;
        p += 8;
        continue;
      }
      if (!bit_is_set(p)) {
        if (run_len == 0) {
          run_start = p;
        }
        if (++run_len == count) {
          range_occupy(run_start, count);
          g_pmm.used_pages += count;
          g_pmm.search_hint = run_start + count;
          if (g_pmm.search_hint >= g_pmm.total_pages) {
            g_pmm.search_hint = 1;
          }
          return page_to_addr(run_start);
        }
      } else {
        run_len = 0;
      }
      p++;
    }
  }
  return 0;
}

/* Kernel threads are preemptible, so every entry point masks interrupts
   for the duration of the bitmap update (single CPU: that is the lock). */
uint64_t pmm_alloc_pages(uint64_t count) {
  uint64_t flags = irq_save();
  uint64_t phys = alloc_pages_unlocked(count);
  irq_restore(flags);
  return phys;
}

uint64_t pmm_alloc_page(void) { return pmm_alloc_pages(1); }

uint64_t pmm_alloc_pages_zeroed(uint64_t count) {
  uint64_t phys = pmm_alloc_pages(count);
  if (phys != 0) {
    memset((void *)(phys + g_pmm.hhdm), 0, count * PAGE_SIZE);
  }
  return phys;
}

void pmm_free_pages(uint64_t phys_addr, uint64_t count) {
  if (phys_addr == 0 || count == 0) {
    return;
  }
  uint64_t flags = irq_save();
  uint64_t freed =
      range_release(addr_to_page(ALIGN_DOWN(phys_addr, PAGE_SIZE)), count);
  g_pmm.used_pages -= (freed < g_pmm.used_pages) ? freed : g_pmm.used_pages;
  irq_restore(flags);
}

void pmm_free_page(uint64_t phys_addr) { pmm_free_pages(phys_addr, 1); }

uint64_t pmm_total_bytes(void) { return g_pmm.usable_pages * PAGE_SIZE; }
uint64_t pmm_free_bytes(void) { return g_pmm.free_pages * PAGE_SIZE; }
uint64_t pmm_used_bytes(void) { return g_pmm.used_pages * PAGE_SIZE; }

bool pmm_self_test(void) {
  uint64_t free_before = g_pmm.free_pages;

  uint64_t a = pmm_alloc_page();
  uint64_t b = pmm_alloc_pages(4);
  if (a == 0 || b == 0 || a == b || (a % PAGE_SIZE) || (b % PAGE_SIZE)) {
    return false;
  }
  if (g_pmm.free_pages != free_before - 5) {
    return false;
  }

  pmm_free_page(a);
  pmm_free_pages(b, 4);
  pmm_free_page(a); /* double free must not change the counters */

  return g_pmm.free_pages == free_before;
}
