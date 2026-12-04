/* 
 * File: kernel.c
 * Author: Kacper Kosiński
 * Year: 2026
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#include "userspace.h"
#include "limine.h"
#include "pmm.h"
#include "mm/vmm.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "axolotl_vec.h"

typedef struct {
  volatile uint32_t *addr;
  uint64_t width;
  uint64_t height;
  uint64_t pitch;
} kosix_fb_t;

static kosix_fb_t g_fb;
static void fb_put_pixel(uint64_t x, uint64_t y, uint32_t color);

static void fb_draw_axolotl_poly(const int16_t *xs, const int16_t *ys,
                                 uint16_t count, int32_t ox, int32_t oy,
                                 uint32_t color) {
  if (count < 3 || g_fb.width == 0 || g_fb.height == 0) {
    return;
  }

  int32_t min_y = (int32_t)ys[0] + oy;
  int32_t max_y = min_y;
  for (uint16_t i = 1; i < count; i++) {
    int32_t py = (int32_t)ys[i] + oy;
    if (py < min_y) min_y = py;
    if (py > max_y) max_y = py;
  }

  if (min_y < 0) min_y = 0;
  if (max_y >= (int32_t)g_fb.height) max_y = (int32_t)g_fb.height - 1;

  for (int32_t y = min_y; y <= max_y; y++) {
    int32_t nodes[64];
    int32_t n_nodes = 0;
    uint16_t j = count - 1U;

    for (uint16_t i = 0; i < count; i++) {
      int32_t yi = (int32_t)ys[i] + oy;
      int32_t yj = (int32_t)ys[j] + oy;
      if ((yi < y && yj >= y) || (yj < y && yi >= y)) {
        int32_t xi = (int32_t)xs[i] + ox;
        int32_t xj = (int32_t)xs[j] + ox;
        int32_t denom = yj - yi;
        if (denom != 0 && n_nodes < 64) {
          nodes[n_nodes++] = xi + ((y - yi) * (xj - xi)) / denom;
        }
      }
      j = i;
    }

    for (int32_t a = 0; a < n_nodes - 1; a++) {
      for (int32_t b = a + 1; b < n_nodes; b++) {
        if (nodes[a] > nodes[b]) {
          int32_t tmp = nodes[a];
          nodes[a] = nodes[b];
          nodes[b] = tmp;
        }
      }
    }

    for (int32_t k = 0; k + 1 < n_nodes; k += 2) {
      int32_t x0 = nodes[k];
      int32_t x1 = nodes[k + 1];
      if (x0 < 0) x0 = 0;
      if (x1 >= (int32_t)g_fb.width) x1 = (int32_t)g_fb.width - 1;
      for (int32_t x = x0; x <= x1; x++) {
        fb_put_pixel((uint64_t)x, (uint64_t)y, color);
      }
    }
  }
}

static void fb_draw_axolotl_center(int32_t y_shift) {
  int32_t ox = ((int32_t)g_fb.width - AXOLOTL_VEC_W) / 2;
  int32_t oy = ((int32_t)g_fb.height - AXOLOTL_VEC_H) / 2 + y_shift;

  for (uint32_t p = 0; p < AXOLOTL_POLY_COUNT; p++) {
    uint16_t off = g_axolotl_polys[p].offset;
    uint16_t cnt = g_axolotl_polys[p].count;
    fb_draw_axolotl_poly(&g_axolotl_x[off], &g_axolotl_y[off], cnt, ox, oy,
                         g_axolotl_polys[p].color);
  }
}



static const uint8_t *glyph8x8(char c) {
  static const uint8_t g_K[8] = {0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00};
  static const uint8_t g_o[8] = {0x00, 0x00, 0x3C, 0x66, 0x66, 0x66, 0x3C, 0x00};
  static const uint8_t g_s[8] = {0x00, 0x00, 0x3E, 0x60, 0x3C, 0x06, 0x7C, 0x00};
  static const uint8_t g_i[8] = {0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x7E, 0x00};
  static const uint8_t g_x[8] = {0x00, 0x00, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x00};
  static const uint8_t g_O[8] = {0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00};
  static const uint8_t g_S[8] = {0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00};
  static const uint8_t g_empty[8] = {0};

  switch (c) {
    case 'K': return g_K;
    case 'o': return g_o;
    case 's': return g_s;
    case 'i': return g_i;
    case 'x': return g_x;
    case 'O': return g_O;
    case 'S': return g_S;
    default:  return g_empty;
  }
}

static void fb_put_pixel(uint64_t x, uint64_t y, uint32_t color) {
  if (g_fb.addr == NULL || x >= g_fb.width || y >= g_fb.height) {
    return;
  }
  uint64_t stride_px = g_fb.pitch / 4ULL;
  g_fb.addr[y * stride_px + x] = color;
}

static void fb_draw_text_scaled(uint64_t x0, uint64_t y0, const char *text,
                                uint32_t fg, uint32_t scale) {
  if (scale == 0 || text == NULL) {
    return;
  }
  uint64_t cursor_x = x0;
  for (size_t idx = 0; text[idx] != '\0'; idx++) {
    const uint8_t *glyph = glyph8x8(text[idx]);
    for (uint64_t row = 0; row < 8; row++) {
      uint8_t bits = glyph[row];
      for (uint64_t col = 0; col < 8; col++) {
        if ((bits & (0x80U >> col)) != 0) {
          for (uint64_t dy = 0; dy < scale; dy++) {
            for (uint64_t dx = 0; dx < scale; dx++) {
              fb_put_pixel(cursor_x + col * scale + dx,
                           y0 + row * scale + dy, fg);
            }
          }
        }
      }
    }
    cursor_x += 9ULL * scale;
  }
}

__attribute__((used, section(".limine_requests"))) static volatile uint64_t
    limine_base_revision[] = LIMINE_BASE_REVISION(3);

__attribute__((
    used,
    section(
        ".limine_requests"))) static volatile struct limine_framebuffer_request
    fb_request = {.id = LIMINE_FRAMEBUFFER_REQUEST_ID, .revision = 0};

__attribute__((used, section(".limine_requests")))
static volatile struct limine_module_request module_request = {
    .id = LIMINE_MODULE_REQUEST_ID,
    .revision = 0
};


extern uintptr_t hhdm_offset;



static void hcf(void) {
  for (;;) {
#if defined(x86_64)
    asm volatile("hlt");
#elif defined(aarch64)
    asm volatile("wfi");
#elif defined(riscv)
    __asm volatile("wfi");
#else
    asm volatile("");
#endif
  }
}

static void demo_task_a(void *arg) {
  (void)arg;
  for (int i = 0; i < 5; ++i) {
    sched_yield();
  }
  sched_exit(0);
}

static void demo_task_b(void *arg) {
  (void)arg;
  for (int i = 0; i < 5; ++i) {
    (void)arg;
    sched_yield();
    
  }
  sched_exit(0);
}

bool kosix_mm_init_from_limine(void);
void kmain(void) {
  if (LIMINE_BASE_REVISION_SUPPORTED(limine_base_revision) == false) {
    hcf();
  }

  if (fb_request.response != NULL &&
      fb_request.response->framebuffer_count > 0) {
    struct limine_framebuffer *fb = fb_request.response->framebuffers[0];
    g_fb.addr = (volatile uint32_t *)fb->address;
    g_fb.width = fb->width;
    g_fb.height = fb->height;
    g_fb.pitch = fb->pitch;

    for (uint64_t y = 0; y < g_fb.height; y++) {
      for (uint64_t x = 0; x < g_fb.width; x++) {
        fb_put_pixel(x, y, 0x00000000U);
      }
    }
    fb_draw_axolotl_center(-36);

    uint32_t scale = 6;
    uint64_t text_w = (7ULL * 9ULL - 1ULL) * scale;
    uint64_t text_x = (g_fb.width > text_w) ? (g_fb.width - text_w) / 2ULL : 0ULL;
    uint64_t text_y = (g_fb.height / 2ULL) - 36ULL + (AXOLOTL_VEC_H / 2ULL) + 28ULL;
    fb_draw_text_scaled(text_x, text_y, "KosixOS", 0x00D8B4FEU, scale);

  for (;;) {
    __asm__ volatile("cli; hlt");
  }
  }

  for (;;) {
    __asm__ volatile("cli; hlt");
  }

  if (!kosix_mm_init_from_limine()) {
    hcf();
  }
  if (pmm_free_bytes() == 0ULL) {
    hcf();
  }
  sched_init();
  task_t *a = sched_task_create(demo_task_a, NULL, 1, TASK_FLAG_KERNEL, 8192U, 0U);
  task_t *b = sched_task_create(demo_task_b, NULL, 1, TASK_FLAG_KERNEL, 8192U, 0U);
  sched_enqueue(a);
  sched_enqueue(b);
  sched_start();

}
