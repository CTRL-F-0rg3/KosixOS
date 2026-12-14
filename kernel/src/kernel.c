/* 
 * File: kernel.c
 * Author: Kacper Kosiński
 * Year: 2026
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#include "arch.h"
#include "console.h"
#include "fbcon.h"
#include "dev/acpi.h"
#include "dev/devio.h"
#include "dev/blk.h"
#include "dev/fb.h"
#include "dev/usb.h"
#include "kstring.h"
#include "limine.h"
#include "pmm.h"
#include "mm/vmm.h"
#include "ksys.h"
#include "proc.h"
#include "power.h"
#include "version.h"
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

static void fb_draw_axolotl_poly(const axolotl_poly_t *poly, int32_t ox,
                                 int32_t oy) {
  if (g_fb.width == 0 || g_fb.height == 0 || poly->count == 0) {
    return;
  }

  int32_t min_y = INT32_MAX;
  int32_t max_y = INT32_MIN;
  for (uint16_t k = 0; k < poly->count; k++) {
    const axolotl_contour_t *ct = &g_axolotl_contours[poly->first + k];
    for (uint16_t i = 0; i < ct->count; i++) {
      int32_t py = (int32_t)g_axolotl_y[ct->offset + i] + oy;
      if (py < min_y) min_y = py;
      if (py > max_y) max_y = py;
    }
  }

  if (min_y < 0) min_y = 0;
  if (max_y >= (int32_t)g_fb.height) max_y = (int32_t)g_fb.height - 1;

  for (int32_t y = min_y; y <= max_y; y++) {
    int32_t nodes[128];
    int32_t n_nodes = 0;

    for (uint16_t k = 0; k < poly->count; k++) {
      const axolotl_contour_t *ct = &g_axolotl_contours[poly->first + k];
      const int16_t *xs = &g_axolotl_x[ct->offset];
      const int16_t *ys = &g_axolotl_y[ct->offset];
      uint16_t j = ct->count - 1U;
      for (uint16_t i = 0; i < ct->count; i++) {
        int32_t yi = (int32_t)ys[i] + oy;
        int32_t yj = (int32_t)ys[j] + oy;
        if ((yi < y && yj >= y) || (yj < y && yi >= y)) {
          int32_t xi = (int32_t)xs[i] + ox;
          int32_t xj = (int32_t)xs[j] + ox;
          if (n_nodes < 128) {
            nodes[n_nodes++] = xi + ((y - yi) * (xj - xi)) / (yj - yi);
          }
        }
        j = i;
      }
    }

    for (int32_t a = 1; a < n_nodes; a++) {
      int32_t v = nodes[a];
      int32_t b = a - 1;
      while (b >= 0 && nodes[b] > v) {
        nodes[b + 1] = nodes[b];
        b--;
      }
      nodes[b + 1] = v;
    }

    for (int32_t k = 0; k + 1 < n_nodes; k += 2) {
      int32_t x0 = nodes[k];
      int32_t x1 = nodes[k + 1];
      if (x0 < 0) x0 = 0;
      if (x1 >= (int32_t)g_fb.width) x1 = (int32_t)g_fb.width - 1;
      for (int32_t x = x0; x <= x1; x++) {
        fb_put_pixel((uint64_t)x, (uint64_t)y, poly->color);
      }
    }
  }
}

static void fb_draw_axolotl_center(int32_t y_shift) {
  int32_t ox = ((int32_t)g_fb.width - AXOLOTL_VEC_W) / 2;
  int32_t oy = ((int32_t)g_fb.height - AXOLOTL_VEC_H) / 2 + y_shift;

  for (uint32_t p = 0; p < AXOLOTL_POLY_COUNT; p++) {
    fb_draw_axolotl_poly(&g_axolotl_polys[p], ox, oy);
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
struct fb_info g_fb_info;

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

static void draw_splash(void) {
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
}

static uint32_t parse_caps(const char *s) {
  uint32_t caps = 0;
  if (s == NULL) return 0;
  for (const char *p = s; *p; p++) {
    if (strncmp(p, "fb", 2) == 0) caps |= CAP_FB;
    if (strncmp(p, "input", 5) == 0) caps |= CAP_INPUT;
    if (strncmp(p, "blk", 3) == 0) caps |= CAP_BLK;
    if (strncmp(p, "power", 5) == 0) caps |= CAP_POWER;
    if (strncmp(p, "dev", 3) == 0) caps |= CAP_DEV;
  }
  return caps;
}

static const char *basename(const char *path) {
  const char *name = path;
  for (const char *p = path; *p; p++) {
    if (*p == '/') name = p + 1;
  }
  return name;
}

static bool has_word(const char *s, const char *word) {
  size_t n = strlen(word);
  for (const char *p = s; p && *p; p++) {
    if ((p == s || p[-1] == ' ' || p[-1] == ',') && strncmp(p, word, n) == 0 &&
        (p[n] == 0 || p[n] == ' ' || p[n] == ',')) {
      return true;
    }
  }
  return false;
}

static bool is_ramdisk(const struct limine_file *f) { return has_word(f->string, "ramdisk"); }

/* A module tagged "ramdisk" is a disk image (GPT with ESP + KosixFS) that
   becomes block device 0. Tagged "live" as well, it turns on live mode:
   the system runs entirely from RAM and physical disks are read-only. */
static void register_ramdisks(void) {
  if (module_request.response == NULL) return;
  for (uint64_t i = 0; i < module_request.response->module_count; i++) {
    struct limine_file *f = module_request.response->modules[i];
    if (!is_ramdisk(f)) continue;
    bool live = has_word(f->string, "live");
    if (blk_register_ram(live ? "KosixOS Live" : "ramdisk", f->address, f->size, live ? BLK_F_LIVE_MEDIUM : 0) >= 0 &&
        live) {
      blk_set_live(true);
      kprintf("[boot] tryb live: system w RAM, dyski fizyczne tylko do odczytu\n");
    }
  }
}

static void spawn_modules(void) {
  if (module_request.response == NULL) {
    kprintf("[boot] no modules\n");
    return;
  }
  for (uint64_t i = 0; i < module_request.response->module_count; i++) {
    struct limine_file *f = module_request.response->modules[i];
    if (is_ramdisk(f)) continue;
    char name[16] = {0};
    const char *base = basename(f->path);
    for (size_t n = 0; n < sizeof(name) - 1 && base[n] && base[n] != '.'; n++) name[n] = base[n];
    if (proc_spawn_elf(name, f->address, f->size, parse_caps(f->string)) < 0) {
      kprintf("[boot] failed to start %s\n", f->path);
    }
  }
}

bool kosix_mm_init_from_limine(void);
void kmain(void) {
  console_init();
  if (LIMINE_BASE_REVISION_SUPPORTED(limine_base_revision) == false) {
    hcf();
  }
  kprintf("\nKosixOS %s\n", KOSIX_VERSION_FULL);

  if (!kosix_mm_init_from_limine() || pmm_free_bytes() == 0ULL) {
    panic("memory init failed");
  }
  vmm_config_t vcfg = {.hhdm_offset = hhdm_offset, .phys_addr_bits = 40, .virt_addr_bits = 48};
  vmm_init(&vcfg);
  kprintf("[mm] %lu MiB free\n", pmm_free_bytes() >> 20);

  if (fb_request.response != NULL &&
      fb_request.response->framebuffer_count > 0) {
    struct limine_framebuffer *fb = fb_request.response->framebuffers[0];
    g_fb.addr = (volatile uint32_t *)fb->address;
    g_fb.width = fb->width;
    g_fb.height = fb->height;
    g_fb.pitch = fb->pitch;
    g_fb_info.phys = (uint64_t)fb->address - hhdm_offset;
    g_fb_info.width = fb->width;
    g_fb_info.height = fb->height;
    g_fb_info.pitch = fb->pitch;
    g_fb_info.bpp = fb->bpp;
    draw_splash();
    if (fb->bpp == 32) {
      uint64_t log_top = g_fb.height / 2ULL + AXOLOTL_VEC_H / 2ULL + 48ULL + 8ULL * 6ULL;
      if (log_top + 64 > g_fb.height) log_top = g_fb.height / 2ULL;
      fbcon_init(g_fb.addr, g_fb.width, g_fb.height, g_fb.pitch, log_top);
    }
    kprintf("[fb] %lux%lu pitch=%lu bpp=%u\n", fb->width, fb->height, fb->pitch, fb->bpp);
  }

  gdt_init();
  idt_init();
  fpu_init();
  syscall_init();
  acpi_init();
  timer_init(PROC_TICK_HZ);
  power_init();
  time_init();
  sys_init(rtc_unix_time());
  devio_init();
  proc_init();

  register_ramdisks();
  ahci_init();
  ahci_register_all();
  nvme_init();
  sdhci_init();
  usb_init();
  spawn_modules();
  proc_start();
}
