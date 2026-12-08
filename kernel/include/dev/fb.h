#ifndef KOSIX_DEV_FB_H
#define KOSIX_DEV_FB_H

#include <stdint.h>

struct fb_info {
  uint64_t phys;
  uint64_t width;
  uint64_t height;
  uint64_t pitch;
  uint64_t bpp;
};

extern struct fb_info g_fb_info;

#endif
