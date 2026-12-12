#include "kipc.h"
#include "pmm.h"
#include <stdbool.h>

#define SHM_MAX 128

struct shm {
  bool used;
  uint64_t phys;
  uint64_t size;
  uint32_t refs;
};

static struct shm g_shm[SHM_MAX];

static struct shm *shm_get(uint64_t id) {
  if (id == 0 || id > SHM_MAX || !g_shm[id - 1].used) return NULL;
  return &g_shm[id - 1];
}

kret_t shm_create(uint64_t size) {
  if (size == 0 || size > (256ULL << 20)) return K_EINVAL;
  uint64_t pages = (size + 4095) / 4096;
  for (int i = 0; i < SHM_MAX; i++) {
    if (g_shm[i].used) continue;
    uint64_t phys = pmm_alloc_pages_zeroed(pages);
    if (phys == 0) return K_ENOMEM;
    g_shm[i].used = true;
    g_shm[i].phys = phys;
    g_shm[i].size = pages * 4096;
    g_shm[i].refs = 0;
    return i + 1;
  }
  return K_ENOMEM;
}

kret_t shm_info(uint64_t id, uint64_t *phys, uint64_t *size) {
  struct shm *s = shm_get(id);
  if (s == NULL) return K_EBADCAP;
  *phys = s->phys;
  *size = s->size;
  return K_OK;
}

void shm_ref(uint64_t id) {
  struct shm *s = shm_get(id);
  if (s != NULL) s->refs++;
}

void shm_unref(uint64_t id) {
  struct shm *s = shm_get(id);
  if (s == NULL || s->refs == 0) return;
  if (--s->refs > 0) return;
  pmm_free_pages(s->phys, s->size / 4096);
  s->used = false;
}
