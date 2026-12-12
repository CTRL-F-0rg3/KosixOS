/*
 * Small kernel heap: power-of-two buckets (32 B .. 2 KiB) carved from single
 * pages, larger requests get their own contiguous page run. Every block keeps
 * a 16-byte header in front of it so kfree() knows where it came from.
 */
#include "slab.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "x86.h"
#include <stdint.h>

#define KM_MAGIC 0x4B4D414CU
#define KM_MIN_SHIFT 5
#define KM_MAX_SHIFT 11
#define KM_BUCKETS (KM_MAX_SHIFT - KM_MIN_SHIFT + 1)
#define KM_PAGE 4096ULL

struct km_header {
  uint32_t magic;
  uint32_t bucket; /* bucket index, or UINT32_MAX for page runs */
  uint64_t pages;  /* page-run length (page runs only) */
};

struct km_free {
  struct km_free *next;
};

static struct km_free *g_free[KM_BUCKETS];

static void *refill(unsigned bucket) {
  uint64_t phys = pmm_alloc_pages(1);
  if (phys == 0) return NULL;
  uint8_t *page = phys_to_virt(phys);
  uint64_t block = 1ULL << (bucket + KM_MIN_SHIFT);
  for (uint64_t off = 0; off + block <= KM_PAGE; off += block) {
    struct km_free *f = (struct km_free *)(page + off);
    f->next = g_free[bucket];
    g_free[bucket] = f;
  }
  return page;
}

void *kmalloc(size_t size) {
  if (size == 0) return NULL;
  uint64_t need = size + sizeof(struct km_header);
  if (need > (1ULL << KM_MAX_SHIFT)) {
    uint64_t pages = (need + KM_PAGE - 1) / KM_PAGE;
    uint64_t phys = pmm_alloc_pages(pages);
    if (phys == 0) return NULL;
    struct km_header *h = phys_to_virt(phys);
    h->magic = KM_MAGIC;
    h->bucket = UINT32_MAX;
    h->pages = pages;
    return h + 1;
  }
  unsigned bucket = 0;
  while ((1ULL << (bucket + KM_MIN_SHIFT)) < need) bucket++;
  uint64_t flags = irq_save();
  if (g_free[bucket] == NULL && refill(bucket) == NULL) {
    irq_restore(flags);
    return NULL;
  }
  struct km_free *f = g_free[bucket];
  g_free[bucket] = f->next;
  irq_restore(flags);
  struct km_header *h = (struct km_header *)f;
  h->magic = KM_MAGIC;
  h->bucket = bucket;
  h->pages = 0;
  return h + 1;
}

void *kzalloc(size_t size) {
  void *p = kmalloc(size);
  if (p != NULL) memset(p, 0, size);
  return p;
}

void kfree(void *ptr) {
  if (ptr == NULL) return;
  struct km_header *h = (struct km_header *)ptr - 1;
  if (h->magic != KM_MAGIC) return;
  h->magic = 0;
  if (h->bucket == UINT32_MAX) {
    pmm_free_pages((uint64_t)h - (uint64_t)phys_to_virt(0), h->pages);
    return;
  }
  if (h->bucket >= KM_BUCKETS) return;
  uint64_t flags = irq_save();
  struct km_free *f = (struct km_free *)h;
  f->next = g_free[h->bucket];
  g_free[h->bucket] = f;
  irq_restore(flags);
}
