/*
  *File: kernel.c 
  * Author: Kacper Kosiński 
  * Year: 2026 
  * SPDK-License-Identifier: GPL-3.0-or-later 
  */
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include "limine.h"

__attribute__((used, section (".limine_requests")))
static volatile LIMINE_BASE_REVISION(3);

__attribute__((used, section(".limine_requests")))
static volatile struct limine_framebuffer_request fb_request = {
  .id = LIMINE_FRAMEBUFFER_REQUEST_ID,
  .revision = 0
};

__attribute__((used, section(".limine_requests")))
static volatile struct limine_memmap_request memmap_request =  {
  .id = LIMINE_MEMMAP_REQUEST_ID,
  .revision = 0
};

static void hcf(void) {
  for (;;) {
  #if defined(__x86_64__)
    __asm__ volatile ("hlt");
  #elif defined(__aarch64__)
    __asm__ volatile ("wfi");
  #elif defined(__riscv)
    __asm__ volatile ("wfi");
  #elif
  }
}

void kmain(void) {
  if (LIMINE_BASE_REVISION_SUPPORTED(3) == false) {
       hcf();
    }
  if (fb_request.response != NULL && fb_request.response->framebuffer_count > 0) {
       struct limine_framebuffer *fb = fb_request.response->framebuffers[0];
       volatile uint32_t *ptr = (volattile uint32_t *)fb->address;
       for (size_t y = 0; y  < fb->height; y++) {
          for (size_t x = 0; x < fb->widtch; x++){
          ptr[y * (fb->pitch / 4) + x] = 0x00224466;
       }
    }
  }
  hcf();

}
