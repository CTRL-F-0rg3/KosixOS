#ifndef KOSIX_DRAW_H
#define KOSIX_DRAW_H

#include <stdint.h>

#include "kosix/ui.h"

#ifdef __cplusplus
extern "C" {
#endif

#define KX_RGB(r, g, b) (0xFF000000u | ((uint32_t)(r) << 16) | ((uint32_t)(g) << 8) | (uint32_t)(b))
#define KX_RGBA(r, g, b, a) (((uint32_t)(a) << 24) | ((uint32_t)(r) << 16) | ((uint32_t)(g) << 8) | (uint32_t)(b))
#define KX_FONT_WIDTH 8
#define KX_FONT_HEIGHT 16

uint32_t kx_blend(uint32_t dst, uint32_t src);
uint32_t kx_shade(uint32_t color, int percent);

void kx_clear(struct kx_canvas *c, uint32_t color);
void kx_pixel(struct kx_canvas *c, int x, int y, uint32_t color);
void kx_fill_rect(struct kx_canvas *c, int x, int y, int w, int h, uint32_t color);
void kx_rect(struct kx_canvas *c, int x, int y, int w, int h, uint32_t color);
void kx_line(struct kx_canvas *c, int x0, int y0, int x1, int y1, uint32_t color);
void kx_fill_circle(struct kx_canvas *c, int cx, int cy, int r, uint32_t color);
void kx_vline(struct kx_canvas *c, int x, int y0, int y1, uint32_t color);
void kx_blit(struct kx_canvas *c, int x, int y, const uint32_t *pixels, int w, int h);

int kx_text(struct kx_canvas *c, int x, int y, const char *utf8, uint32_t color, int scale);
int kx_text_width(const char *utf8, int scale);

#ifdef __cplusplus
}
#endif

#endif
