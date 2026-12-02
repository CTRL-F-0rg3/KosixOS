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

typedef struct {
  volatile uint32_t *addr;
  uint64_t width;
  uint64_t height;
  uint64_t pitch;
} kosix_fb_t;

static kosix_fb_t g_fb = {0};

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

static void halt_forever(void) {
  for (;;) {
    __asm__ volatile("cli; hlt");
  }
}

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
        fb_put_pixel(x, y, 0x00101828);
      }
    }
    fb_draw_text_scaled(40, 80, "KosixOS", 0x00FFFFFF, 8);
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
}
