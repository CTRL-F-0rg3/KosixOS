/* 
 * File: kernel.c
 * Author: Kacper Kosiński
 * Year: 2026
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#include "userspace.h"
#include "limine.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

attribute((used, section(".limine_requests"))) static volatile uint64_t
    limine_base_revision[] = LIMINE_BASE_REVISION(3);

attribute((
    used,
    section(
        ".limine_requests"))) static volatile struct limine_framebuffer_request
    fb_request = {.id = LIMINE_FRAMEBUFFER_REQUEST_ID, .revision = 0};

__attribute__((used, section(".limine_requests")))
static volatile struct limine_module_request module_request = {
    .id = LIMINE_MODULE_REQUEST_ID,
    .revision = 0
};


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

void kmain(void) {
  if (LIMINE_BASE_REVISION_SUPPORTED(limine_base_revision) == false) {
    hcf();
  }

  if (fb_request.response != NULL &&
      fb_request.response->framebuffer_count > 0) {
    struct limine_framebuffer *fb = fb_request.response->framebuffers[0];
    volatile uint32_t *ptr = (volatile uint32_t *)fb->address;
    for (size_t y = 0; y < fb->height; y++) {
      for (size_t x = 0; x < fb->width; x++) {
        ptr[y * (fb->pitch / 4) + x] = 0x00224466;
      }
    }
  }

  if (!kosix_mm_init_limine()) {
    hcf();
  }
  if (pmm_free_bytes() == 0ULL) {
    hcf();
  }
}