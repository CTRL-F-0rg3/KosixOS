#ifndef SYS_CANVAS_HPP
#define SYS_CANVAS_HPP

#include "sys/base.hpp"

namespace sys {

struct Image {
	int width = 0;
	int height = 0;
	Vec<uint32_t> pixels;

	Image() = default;
	Image(int w, int h, uint32_t fill = 0) : width(w), height(h) { pixels.resize((size_t)max(w, 0) * max(h, 0), fill); }
	uint32_t at(int x, int y) const { return pixels[(size_t)y * width + x]; }
	bool empty() const { return width <= 0 || height <= 0; }
};

struct Mask {
	int width = 0;
	int height = 0;
	Vec<uint8_t> data;
};

class Path {
public:
	Path &move(float x, float y);
	Path &line(float x, float y);
	Path &quad(float cx, float cy, float x, float y);
	Path &cubic(float c1x, float c1y, float c2x, float c2y, float x, float y);
	Path &close();
	Path &polygon(const float *xy, int points);
	Path &rect(float x, float y, float w, float h, bool reverse = false);
	Path &frame(float x, float y, float w, float h, float t);
	Path &circle(float cx, float cy, float r, bool reverse = false);
	Path &ellipse(float cx, float cy, float rx, float ry, bool reverse = false);
	Path &ring(float cx, float cy, float r, float width);
	Path &arc(float cx, float cy, float r, float width, float from_deg, float to_deg);
	Path &stroke(float x0, float y0, float x1, float y1, float width);
	Path &polyline(const float *xy, int points, float width);

	Mask rasterize(int width, int height, float scale, float dx = 0, float dy = 0) const;

private:
	struct Segment {
		float x0, y0, x1, y1;
	};
	Vec<Segment> segments_;
	float sx_ = 0, sy_ = 0, cx_ = 0, cy_ = 0;
};

enum class Fill { Solid, Vertical, Horizontal, Glass };

struct Paint {
	Fill kind = Fill::Solid;
	Color a = 0;
	Color b = 0;

	Paint() = default;
	Paint(Color c) : a(c), b(c) {}
	static Paint vertical(Color top, Color bottom) { return {Fill::Vertical, top, bottom}; }
	static Paint horizontal(Color left, Color right) { return {Fill::Horizontal, left, right}; }
	static Paint glass(Color tint) { return {Fill::Glass, tint, tint}; }

private:
	Paint(Fill k, Color x, Color y) : kind(k), a(x), b(y) {}
};

class Canvas {
public:
	Canvas(uint32_t *pixels, int width, int height, int stride, bool layer = false);

	int width() const { return width_; }
	int height() const { return height_; }
	Rect bounds() const { return {0, 0, width_, height_}; }
	Rect clip() const { return clip_; }
	Rect set_clip(Rect r);
	uint8_t set_alpha(uint8_t a);
	void set_backdrop(const Image *backdrop) { backdrop_ = backdrop; }
	uint32_t *row(int y) { return pixels_ + (size_t)y * stride_; }

	void clear(Rect r, Color c = 0);
	void fill_rect(Rect r, Paint p);
	void fill_rounded(Rect r, int radius, Paint p);
	void stroke_rounded(Rect r, int radius, int width, Color c);
	void fill_circle(int cx, int cy, int r, Paint p);
	void shadow(Rect r, int radius, int blur, Color c, int dx = 0, int dy = 0);
	void draw_mask(const Mask &m, int x, int y, Color c);
	void fill_path(const Path &p, int x, int y, int w, int h, float scale, Color c);
	void line(int x0, int y0, int x1, int y1, int width, Color c);
	void blit(const Image &img, int x, int y);
	void blit_scaled(const Image &img, Rect dst);

	void put(int x, int y, Color c, uint32_t coverage);

private:
	Color paint_at(const Paint &p, const Rect &r, int x, int y) const;
	uint32_t rounded_coverage(const Rect &r, int radius, int x, int y) const;

	uint32_t *pixels_;
	int width_, height_, stride_;
	Rect clip_;
	uint8_t alpha_ = 255;
	bool layer_;
	const Image *backdrop_ = nullptr;
};

}

#endif
