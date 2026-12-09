#include "mm/vmm.h"
#include "mm/caps.h"
#include "pmm.h"
#include "kstring.h"
#include "x86.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifndef SZ_4K
#define SZ_4K (4096ULL)
#endif
#ifndef SZ_2M
#define SZ_2M (2ULL * 1024ULL * 1024ULL)
#endif
#ifndef SZ_1G
#define SZ_1G (1024ULL * 1024ULL * 1024ULL)
#endif

#define PTE_P (1ULL << 0)
#define PTE_W (1ULL << 1)
#define PTE_U (1ULL << 2)
#define PTE_PWT (1ULL << 3)
#define PTE_PCD (1ULL << 4)
#define PTE_PS (1ULL << 7)
#define PTE_OWNED (1ULL << 9)
#define PTE_NX (1ULL << 63)
#define PTE_ADDR 0x000FFFFFFFFFF000ULL

static uint64_t g_hhdm;
static uint64_t g_kernel_space;

static bool is_aligned(uint64_t val, uint64_t align) {
  return (val & (align - 1ULL)) == 0ULL;
}

static uint64_t pick_page_size(uint64_t virt, uint64_t phys, uint64_t rem,
                               uint64_t flags, const mm_caps_t *caps) {
  if (!(flags & VMM_HUGE_1G) && !(flags & VMM_HUGE_2M)) {
    return SZ_4K;
  }
  if (caps->has_1g_pages && (flags & VMM_HUGE_1G) && rem >= SZ_1G &&
      is_aligned(virt, SZ_1G) && is_aligned(phys, SZ_1G)) {
    return SZ_1G;
  }
  if (caps->has_2m_pages && rem >= SZ_2M && is_aligned(virt, SZ_2M) &&
      is_aligned(phys, SZ_2M)) {
    return SZ_2M;
  }
  return SZ_4K;
}

void *phys_to_virt(uint64_t phys_addr) { return (void *)(phys_addr + g_hhdm); }

static uint64_t *table(uint64_t phys) { return (uint64_t *)(phys + g_hhdm); }

static uint64_t leaf_bits(uint64_t flags) {
  uint64_t e = PTE_P;
  if (flags & VMM_WRITE) e |= PTE_W;
  if (flags & VMM_USER) e |= PTE_U;
  if (!(flags & VMM_EXEC)) e |= PTE_NX;
  if (flags & VMM_NOCACHE) e |= PTE_PCD | PTE_PWT;
  if (flags & VMM_WTHRU) e |= PTE_PWT;
  if (flags & VMM_OWNED) e |= PTE_OWNED;
  return e;
}

static uint64_t new_table(void) { return pmm_alloc_pages_zeroed(1); }

static bool split_huge(uint64_t *entry, int level) {
  uint64_t old = *entry;
  uint64_t t = new_table();
  if (t == 0) return false;
  uint64_t step = level == 3 ? SZ_1G / 512 : SZ_4K;
  uint64_t base = old & PTE_ADDR & ~(level == 3 ? SZ_1G - 1 : SZ_2M - 1);
  uint64_t attrs = old & ~PTE_ADDR;
  if (level == 2) attrs &= ~PTE_PS;
  uint64_t *nt = table(t);
  for (int i = 0; i < 512; i++) nt[i] = (base + (uint64_t)i * step) | attrs;
  *entry = t | (old & (PTE_P | PTE_W | PTE_U));
  return true;
}

static uint64_t *walk(uint64_t space, uint64_t va, int stop_level, bool create, uint64_t flags) {
  uint64_t *t = table(space);
  for (int level = 4; level > stop_level; level--) {
    unsigned idx = (va >> (12 + 9 * (level - 1))) & 0x1FF;
    uint64_t e = t[idx];
    if (!(e & PTE_P)) {
      if (!create) return NULL;
      uint64_t nt = new_table();
      if (nt == 0) return NULL;
      t[idx] = nt | PTE_P | PTE_W | ((flags & VMM_USER) ? PTE_U : 0);
    } else {
      if (level <= 3 && (e & PTE_PS)) {
        if (!create || !split_huge(&t[idx], level)) return NULL;
      }
      if ((flags & VMM_USER) && !(t[idx] & PTE_U)) t[idx] |= PTE_U;
    }
    t = table(t[idx] & PTE_ADDR);
  }
  return &t[(va >> (12 + 9 * (stop_level - 1))) & 0x1FF];
}

bool vmm_map_in(uint64_t space, uint64_t virt_addr, uint64_t phys_addr,
                uint64_t size, uint64_t flags) {
  const mm_caps_t *caps = mm_caps_get();
  if (caps == NULL || size == 0ULL) {
    return false;
  }

  if (size - 1ULL > ~virt_addr) {
    return false;
  }
  if (phys_addr > caps->max_phys_addr ||
      size - 1ULL > caps->max_phys_addr - phys_addr) {
    return false;
  }

  bool current = (read_cr3() & PTE_ADDR) == space;
  uint64_t mapped = 0ULL;
  while (mapped < size) {
    uint64_t rem = size - mapped;
    uint64_t cur_virt = virt_addr + mapped;
    uint64_t cur_phys = phys_addr + mapped;
    uint64_t step = pick_page_size(cur_virt, cur_phys, rem, flags, caps);
    int level = step == SZ_1G ? 3 : step == SZ_2M ? 2 : 1;

    uint64_t *pte = walk(space, cur_virt, level, true, flags);
    if (pte == NULL) {
      return false;
    }
    *pte = cur_phys | leaf_bits(flags) | (level > 1 ? PTE_PS : 0);
    if (current) {
      invlpg(cur_virt);
    }

    mapped += step;
  }

  return true;
}

bool vmm_map_range(uint64_t virt_addr, uint64_t phys_addr, uint64_t size,
                   uint64_t flags) {
  return vmm_map_in(read_cr3() & PTE_ADDR, virt_addr, phys_addr, size, flags);
}

void vmm_unmap_in(uint64_t space, uint64_t virt_addr, uint64_t size) {
  bool current = (read_cr3() & PTE_ADDR) == space;
  for (uint64_t off = 0; off < size; off += SZ_4K) {
    uint64_t *pte = walk(space, virt_addr + off, 1, false, 0);
    if (pte == NULL || !(*pte & PTE_P)) continue;
    if (*pte & PTE_OWNED) pmm_free_page(*pte & PTE_ADDR);
    *pte = 0;
    if (current) invlpg(virt_addr + off);
  }
}

bool vmm_protect_in(uint64_t space, uint64_t virt_addr, uint64_t size, uint64_t flags) {
  bool current = (read_cr3() & PTE_ADDR) == space;
  bool all = true;
  for (uint64_t off = 0; off < size; off += SZ_4K) {
    uint64_t *pte = walk(space, virt_addr + off, 1, false, 0);
    if (pte == NULL || !(*pte & PTE_P) || !(*pte & PTE_U)) {
      all = false;
      continue;
    }
    uint64_t keep = *pte & (PTE_ADDR | PTE_OWNED | PTE_PCD | PTE_PWT);
    *pte = keep | leaf_bits((flags & (VMM_WRITE | VMM_EXEC)) | VMM_USER);
    if (current) invlpg(virt_addr + off);
  }
  return all;
}

bool vmm_unmap_range(uint64_t virt_addr, uint64_t size) {
  vmm_unmap_in(read_cr3() & PTE_ADDR, virt_addr, size);
  return true;
}

uint64_t vmm_translate(uint64_t space, uint64_t virt_addr) {
  uint64_t *t = table(space);
  for (int level = 4; level >= 1; level--) {
    unsigned idx = (virt_addr >> (12 + 9 * (level - 1))) & 0x1FF;
    uint64_t e = t[idx];
    if (!(e & PTE_P)) return 0;
    if (level == 1 || (level <= 3 && (e & PTE_PS))) {
      uint64_t mask = (1ULL << (12 + 9 * (level - 1))) - 1;
      return ((e & PTE_ADDR) & ~mask) | (virt_addr & mask);
    }
    t = table(e & PTE_ADDR);
  }
  return 0;
}

int vmm_map_user(uintptr_t va, uintptr_t pa, uint32_t flags) {
  return vmm_map_range((uint64_t)va, (uint64_t)pa, SZ_4K, (uint64_t)flags | VMM_OWNED) ? 0 : -1;
}

void *vmm_map_mmio(uint64_t phys_addr, uint64_t size) {
  uint64_t base = phys_addr & ~(SZ_4K - 1);
  uint64_t end = (phys_addr + size + SZ_4K - 1) & ~(SZ_4K - 1);
  if (!vmm_map_in(g_kernel_space, base + g_hhdm, base, end - base,
                  VMM_READ | VMM_WRITE | VMM_NOCACHE)) {
    return NULL;
  }
  return (void *)(phys_addr + g_hhdm);
}

uint64_t vmm_kernel_space(void) { return g_kernel_space; }

uint64_t vmm_space_create(void) {
  uint64_t space = new_table();
  if (space == 0) return 0;
  uint64_t *dst = table(space);
  uint64_t *src = table(g_kernel_space);
  for (int i = 256; i < 512; i++) dst[i] = src[i];
  return space;
}

static void free_level(uint64_t phys, int level) {
  uint64_t *t = table(phys);
  for (int i = 0; i < 512; i++) {
    uint64_t e = t[i];
    if (!(e & PTE_P)) continue;
    if (level == 1) {
      if (e & PTE_OWNED) pmm_free_page(e & PTE_ADDR);
    } else if (!(e & PTE_PS)) {
      free_level(e & PTE_ADDR, level - 1);
    }
  }
  pmm_free_page(phys);
}

void vmm_space_destroy(uint64_t space) {
  if (space == 0 || space == g_kernel_space) return;
  uint64_t *t = table(space);
  for (int i = 0; i < 256; i++) {
    if (t[i] & PTE_P) free_level(t[i] & PTE_ADDR, 3);
  }
  pmm_free_page(space);
}

void vmm_init(const vmm_config_t *cfg) {
  g_hhdm = cfg->hhdm_offset;
  g_kernel_space = read_cr3() & PTE_ADDR;
  uint64_t *top = table(g_kernel_space);
  for (int i = 256; i < 512; i++) {
    if (!(top[i] & PTE_P)) {
      uint64_t t = new_table();
      if (t != 0) top[i] = t | PTE_P | PTE_W;
    }
  }
  __asm__ volatile("mov %%cr0, %%rax; or $0x10000, %%rax; mov %%rax, %%cr0" : : : "rax");
}
