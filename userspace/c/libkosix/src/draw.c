#include <stdlib.h>

#include "font8x16.h"
#include "kosix/draw.h"

static int clamp(int v, int lo, int hi)
{
	return v < lo ? lo : v > hi ? hi : v;
}

uint32_t kx_blend(uint32_t dst, uint32_t src)
{
	uint32_t a = src >> 24;
	if (a == 255)
		return src;
	if (a == 0)
		return dst;
	uint32_t out = 0xFF000000u;
	for (int shift = 0; shift < 24; shift += 8) {
		uint32_t s = (src >> shift) & 0xFF;
		uint32_t d = (dst >> shift) & 0xFF;
		out |= ((s * a + d * (255 - a)) / 255) << shift;
	}
	return out;
}

uint32_t kx_shade(uint32_t color, int percent)
{
	uint32_t out = color & 0xFF000000u;
	for (int shift = 0; shift < 24; shift += 8) {
		int v = (int)((color >> shift) & 0xFF) * percent / 100;
		out |= (uint32_t)clamp(v, 0, 255) << shift;
	}
	return out;
}

void kx_pixel(struct kx_canvas *c, int x, int y, uint32_t color)
{
	if (x < 0 || y < 0 || x >= c->width || y >= c->height)
		return;
	uint32_t *p = &c->pixels[y * c->stride + x];
	*p = kx_blend(*p, color);
}

void kx_fill_rect(struct kx_canvas *c, int x, int y, int w, int h, uint32_t color)
{
	int x0 = clamp(x, 0, c->width), x1 = clamp(x + w, 0, c->width);
	int y0 = clamp(y, 0, c->height), y1 = clamp(y + h, 0, c->height);
	bool opaque = (color >> 24) == 255;
	for (int row = y0; row < y1; row++) {
		uint32_t *line = &c->pixels[row * c->stride];
		for (int col = x0; col < x1; col++)
			line[col] = opaque ? color : kx_blend(line[col], color);
	}
}

void kx_clear(struct kx_canvas *c, uint32_t color)
{
	kx_fill_rect(c, 0, 0, c->width, c->height, color | 0xFF000000u);
}

void kx_rect(struct kx_canvas *c, int x, int y, int w, int h, uint32_t color)
{
	kx_fill_rect(c, x, y, w, 1, color);
	kx_fill_rect(c, x, y + h - 1, w, 1, color);
	kx_fill_rect(c, x, y + 1, 1, h - 2, color);
	kx_fill_rect(c, x + w - 1, y + 1, 1, h - 2, color);
}

void kx_vline(struct kx_canvas *c, int x, int y0, int y1, uint32_t color)
{
	kx_fill_rect(c, x, y0, 1, y1 - y0, color);
}

void kx_line(struct kx_canvas *c, int x0, int y0, int x1, int y1, uint32_t color)
{
	int dx = abs(x1 - x0), sx = x0 < x1 ? 1 : -1;
	int dy = -abs(y1 - y0), sy = y0 < y1 ? 1 : -1;
	int err = dx + dy;
	for (;;) {
		kx_pixel(c, x0, y0, color);
		if (x0 == x1 && y0 == y1)
			return;
		int e2 = 2 * err;
		if (e2 >= dy) {
			err += dy;
			x0 += sx;
		}
		if (e2 <= dx) {
			err += dx;
			y0 += sy;
		}
	}
}

void kx_fill_circle(struct kx_canvas *c, int cx, int cy, int r, uint32_t color)
{
	for (int dy = -r; dy <= r; dy++) {
		int span = 0;
		while ((span + 1) * (span + 1) + dy * dy <= r * r)
			span++;
		kx_fill_rect(c, cx - span, cy + dy, span * 2 + 1, 1, color);
	}
}

void kx_blit(struct kx_canvas *c, int x, int y, const uint32_t *pixels, int w, int h)
{
	for (int row = 0; row < h; row++)
		for (int col = 0; col < w; col++)
			kx_pixel(c, x + col, y + row, pixels[row * w + col]);
}

static uint32_t next_codepoint(const char **s)
{
	const unsigned char *p = (const unsigned char *)*s;
	uint32_t cp = *p++;
	int more = cp >= 0xF0 ? 3 : cp >= 0xE0 ? 2 : cp >= 0xC0 ? 1 : 0;
	if (more)
		cp &= 0x3F >> more;
	while (more-- && (*p & 0xC0) == 0x80)
		cp = (cp << 6) | (*p++ & 0x3F);
	*s = (const char *)p;
	return cp;
}

static const uint8_t *glyph(uint32_t cp)
{
	for (int i = 0; i < FONT_GLYPHS; i++)
		if (g_font_codepoints[i] == cp)
			return g_font_bits[i];
	return g_font_bits['?' - 0x20];
}

static void draw_glyph(struct kx_canvas *c, int x, int y, const uint8_t *bits, uint32_t color, int scale)
{
	for (int row = 0; row < FONT_H; row++)
		for (int col = 0; col < FONT_W; col++)
			if (bits[row] & (0x80 >> col))
				kx_fill_rect(c, x + col * scale, y + row * scale, scale, scale, color);
}

int kx_text(struct kx_canvas *c, int x, int y, const char *utf8, uint32_t color, int scale)
{
	int start = x;
	while (*utf8) {
		uint32_t cp = next_codepoint(&utf8);
		if (cp == '\n') {
			x = start;
			y += FONT_H * scale;
			continue;
		}
		draw_glyph(c, x, y, glyph(cp), color, scale);
		x += FONT_W * scale;
	}
	return x;
}

int kx_text_width(const char *utf8, int scale)
{
	int width = 0;
	while (*utf8) {
		next_codepoint(&utf8);
		width += FONT_W * scale;
	}
	return width;
}
