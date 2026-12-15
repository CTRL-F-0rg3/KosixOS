#include <math.h>

#include "sys/canvas.hpp"

namespace sys {

static constexpr float PI = 3.14159265f;

Path &Path::move(float x, float y)
{
	if (cx_ != sx_ || cy_ != sy_)
		segments_.push({cx_, cy_, sx_, sy_});
	sx_ = cx_ = x;
	sy_ = cy_ = y;
	return *this;
}

Path &Path::line(float x, float y)
{
	segments_.push({cx_, cy_, x, y});
	cx_ = x;
	cy_ = y;
	return *this;
}

Path &Path::quad(float qx, float qy, float x, float y)
{
	float x0 = cx_, y0 = cy_;
	int steps = 12;
	for (int i = 1; i <= steps; i++) {
		float t = (float)i / steps, u = 1 - t;
		line(u * u * x0 + 2 * u * t * qx + t * t * x, u * u * y0 + 2 * u * t * qy + t * t * y);
	}
	return *this;
}

Path &Path::cubic(float c1x, float c1y, float c2x, float c2y, float x, float y)
{
	float x0 = cx_, y0 = cy_;
	int steps = 16;
	for (int i = 1; i <= steps; i++) {
		float t = (float)i / steps, u = 1 - t;
		float a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t;
		line(a * x0 + b * c1x + c * c2x + d * x, a * y0 + b * c1y + c * c2y + d * y);
	}
	return *this;
}

Path &Path::close()
{
	if (cx_ != sx_ || cy_ != sy_)
		line(sx_, sy_);
	return *this;
}

Path &Path::polygon(const float *xy, int points)
{
	move(xy[0], xy[1]);
	for (int i = 1; i < points; i++)
		line(xy[2 * i], xy[2 * i + 1]);
	return close();
}

Path &Path::rect(float x, float y, float w, float h, bool reverse)
{
	float cw[] = {x, y, x + w, y, x + w, y + h, x, y + h};
	float ccw[] = {x, y, x, y + h, x + w, y + h, x + w, y};
	return polygon(reverse ? ccw : cw, 4);
}

Path &Path::frame(float x, float y, float w, float h, float t)
{
	rect(x, y, w, h);
	return rect(x + t, y + t, w - 2 * t, h - 2 * t, true);
}

Path &Path::ellipse(float cx, float cy, float rx, float ry, bool reverse)
{
	int steps = 36;
	for (int i = 0; i <= steps; i++) {
		float a = (reverse ? steps - i : i) * 2 * PI / steps;
		float x = cx + rx * cosf(a), y = cy + ry * sinf(a);
		if (i == 0)
			move(x, y);
		else
			line(x, y);
	}
	return close();
}

Path &Path::circle(float cx, float cy, float r, bool reverse) { return ellipse(cx, cy, r, r, reverse); }

Path &Path::ring(float cx, float cy, float r, float width)
{
	circle(cx, cy, r + width / 2);
	return circle(cx, cy, r - width / 2, true);
}

Path &Path::arc(float cx, float cy, float r, float width, float from, float to)
{
	int steps = 24;
	float outer = r + width / 2, inner = r - width / 2;
	for (int i = 0; i <= steps; i++) {
		float a = (from + (to - from) * i / steps) * PI / 180;
		float x = cx + outer * cosf(a), y = cy - outer * sinf(a);
		if (i == 0)
			move(x, y);
		else
			line(x, y);
	}
	for (int i = steps; i >= 0; i--) {
		float a = (from + (to - from) * i / steps) * PI / 180;
		line(cx + inner * cosf(a), cy - inner * sinf(a));
	}
	return close();
}

Path &Path::stroke(float x0, float y0, float x1, float y1, float width)
{
	float dx = x1 - x0, dy = y1 - y0, len = sqrtf(dx * dx + dy * dy);
	if (len <= 0)
		return *this;
	float nx = -dy / len * width / 2, ny = dx / len * width / 2;
	float ex = dx / len * width / 4, ey = dy / len * width / 4;
	float pts[] = {x0 + nx - ex, y0 + ny - ey, x1 + nx + ex, y1 + ny + ey, x1 - nx + ex, y1 - ny + ey, x0 - nx - ex, y0 - ny - ey};
	return polygon(pts, 4);
}

Path &Path::polyline(const float *xy, int points, float width)
{
	for (int i = 0; i + 1 < points; i++)
		stroke(xy[2 * i], xy[2 * i + 1], xy[2 * i + 2], xy[2 * i + 3], width);
	return *this;
}

static void accumulate_line(Vec<float> &acc, int w, int h, float x0, float y0, float x1, float y1)
{
	if (y0 == y1)
		return;
	float dir = 1;
	if (y0 > y1) {
		swap(x0, x1);
		swap(y0, y1);
		dir = -1;
	}
	float dxdy = (x1 - x0) / (y1 - y0);
	float x = x0;
	if (y0 < 0) {
		x -= y0 * dxdy;
		y0 = 0;
	}
	y1 = min(y1, (float)h);
	for (int y = (int)y0; (float)y < y1; y++) {
		size_t base = (size_t)y * w;
		float dy = min((float)(y + 1), y1) - max((float)y, y0);
		float xnext = x + dxdy * dy;
		float d = dy * dir;
		float a = clamp(min(x, xnext), 0.0f, (float)w - 0.001f);
		float b = clamp(max(x, xnext), 0.0f, (float)w - 0.001f);
		float af = floorf(a);
		int ai = (int)af;
		int bi = (int)ceilf(b);
		if (bi <= ai + 1) {
			float xm = 0.5f * (a + b) - af;
			acc[base + ai] += d - d * xm;
			acc[base + ai + 1] += d * xm;
		} else {
			float s = 1.0f / (b - a);
			float a0f = a - af;
			float a0 = 0.5f * s * (1 - a0f) * (1 - a0f);
			float b1f = b - bi + 1;
			float am = 0.5f * s * b1f * b1f;
			acc[base + ai] += d * a0;
			if (bi == ai + 2) {
				acc[base + ai + 1] += d * (1 - a0 - am);
			} else {
				float a1 = s * (1.5f - a0f);
				acc[base + ai + 1] += d * (a1 - a0);
				for (int xi = ai + 2; xi < bi - 1; xi++)
					acc[base + xi] += d * s;
				float a2 = a1 + (bi - ai - 3) * s;
				acc[base + bi - 1] += d * (1 - a2 - am);
			}
			acc[base + bi] += d * am;
		}
		x = xnext;
	}
}

Mask Path::rasterize(int width, int height, float scale, float dx, float dy) const
{
	Mask m;
	m.width = max(width, 1);
	m.height = max(height, 1);
	Vec<float> acc;
	acc.resize((size_t)m.width * m.height + m.width + 2, 0.0f);
	auto draw = [&](const Segment &s) {
		accumulate_line(acc, m.width, m.height, s.x0 * scale + dx, s.y0 * scale + dy, s.x1 * scale + dx, s.y1 * scale + dy);
	};
	for (const Segment &s : segments_)
		draw(s);
	if (cx_ != sx_ || cy_ != sy_)
		draw({cx_, cy_, sx_, sy_});
	m.data.resize((size_t)m.width * m.height, 0);
	float sum = 0;
	for (size_t i = 0; i < m.data.size(); i++) {
		sum += acc[i];
		m.data[i] = (uint8_t)(min(fabsf(sum), 1.0f) * 255 + 0.5f);
	}
	return m;
}

Canvas::Canvas(uint32_t *pixels, int width, int height, int stride, bool layer)
    : pixels_(pixels), width_(width), height_(height), stride_(stride), clip_(0, 0, width, height), layer_(layer)
{
}

Rect Canvas::set_clip(Rect r)
{
	Rect old = clip_;
	clip_ = r.intersect(bounds());
	return old;
}

uint8_t Canvas::set_alpha(uint8_t a)
{
	uint8_t old = alpha_;
	alpha_ = a;
	return old;
}

static uint32_t mul(uint32_t a, uint32_t b) { return (a * b + 127) / 255; }

void Canvas::put(int x, int y, Color c, uint32_t coverage)
{
	uint32_t a = mul(mul(c >> 24, coverage), alpha_);
	if (a == 0)
		return;
	uint32_t &d = pixels_[(size_t)y * stride_ + x];
	if (a >= 255) {
		d = c | 0xFF000000u;
		return;
	}
	if (!layer_) {
		d = 0xFF000000u | (mix(d, c, (int)a) & 0xFFFFFFu);
		return;
	}
	uint32_t da = d >> 24;
	uint32_t oa = a + mul(da, 255 - a);
	if (oa == 0)
		return;
	uint32_t out = oa << 24;
	for (int s = 0; s < 24; s += 8) {
		uint32_t sc = (c >> s) & 0xFF, dc = (d >> s) & 0xFF;
		out |= ((sc * a + dc * mul(da, 255 - a)) / oa) << s;
	}
	d = out;
}

void Canvas::clear(Rect r, Color c)
{
	r = r.intersect(clip_);
	for (int y = r.y; y < r.bottom(); y++) {
		uint32_t *line = row(y);
		for (int x = r.x; x < r.right(); x++)
			line[x] = c;
	}
}

Color Canvas::paint_at(const Paint &p, const Rect &r, int x, int y) const
{
	switch (p.kind) {
	case Fill::Vertical:
		return mix(p.a, p.b, r.h <= 1 ? 0 : (y - r.y) * 255 / (r.h - 1));
	case Fill::Horizontal:
		return mix(p.a, p.b, r.w <= 1 ? 0 : (x - r.x) * 255 / (r.w - 1));
	case Fill::Glass:
		if (backdrop_ && x < backdrop_->width && y < backdrop_->height)
			return 0xFF000000u | (mix(backdrop_->at(x, y), p.a | 0xFF000000u, alpha(p.a)) & 0xFFFFFFu);
		return p.a | 0xFF000000u;
	default:
		return p.a;
	}
}

uint32_t Canvas::rounded_coverage(const Rect &r, int radius, int x, int y) const
{
	int cx = x < r.x + radius ? r.x + radius : x >= r.right() - radius ? r.right() - radius : -1;
	int cy = y < r.y + radius ? r.y + radius : y >= r.bottom() - radius ? r.bottom() - radius : -1;
	if (cx < 0 || cy < 0)
		return 255;
	float fx = x + 0.5f - cx, fy = y + 0.5f - cy;
	float d = radius - sqrtf(fx * fx + fy * fy) + 0.5f;
	return (uint32_t)(clamp(d, 0.0f, 1.0f) * 255);
}

void Canvas::fill_rect(Rect r, Paint p) { fill_rounded(r, 0, p); }

void Canvas::fill_rounded(Rect r, int radius, Paint p)
{
	radius = clamp(radius, 0, min(r.w, r.h) / 2);
	Rect area = r.intersect(clip_);
	for (int y = area.y; y < area.bottom(); y++) {
		bool band = y < r.y + radius || y >= r.bottom() - radius;
		for (int x = area.x; x < area.right(); x++) {
			uint32_t cov = band ? rounded_coverage(r, radius, x, y) : 255;
			if (cov)
				put(x, y, paint_at(p, r, x, y), cov);
		}
	}
}

void Canvas::stroke_rounded(Rect r, int radius, int width, Color c)
{
	radius = clamp(radius, 0, min(r.w, r.h) / 2);
	Rect inner = r.inset(width);
	int iradius = max(radius - width, 0);
	Rect area = r.intersect(clip_);
	for (int y = area.y; y < area.bottom(); y++) {
		for (int x = area.x; x < area.right(); x++) {
			uint32_t outer = rounded_coverage(r, radius, x, y);
			uint32_t in = inner.contains(x, y) ? rounded_coverage(inner, iradius, x, y) : 0;
			if (outer > in)
				put(x, y, c, outer - in);
		}
	}
}

void Canvas::fill_circle(int cx, int cy, int r, Paint p) { fill_rounded({cx - r, cy - r, 2 * r, 2 * r}, r, p); }

void Canvas::shadow(Rect r, int radius, int blur, Color c, int dx, int dy)
{
	r = r.offset(dx, dy);
	Rect area = r.outset(blur).intersect(clip_);
	float half = blur / 2.0f;
	for (int y = area.y; y < area.bottom(); y++) {
		for (int x = area.x; x < area.right(); x++) {
			float qx = max(max((float)(r.x + radius) - (x + 0.5f), (x + 0.5f) - (float)(r.right() - radius)), 0.0f);
			float qy = max(max((float)(r.y + radius) - (y + 0.5f), (y + 0.5f) - (float)(r.bottom() - radius)), 0.0f);
			float dist = sqrtf(qx * qx + qy * qy) - radius;
			float t = clamp((dist + half) / (float)max(blur, 1), 0.0f, 1.0f);
			float k = 1 - t * t * (3 - 2 * t);
			if (k > 0)
				put(x, y, c, (uint32_t)(k * 255));
		}
	}
}

void Canvas::draw_mask(const Mask &m, int x, int y, Color c)
{
	Rect area = Rect(x, y, m.width, m.height).intersect(clip_);
	for (int py = area.y; py < area.bottom(); py++) {
		const uint8_t *src = &m.data[(size_t)(py - y) * m.width];
		for (int px = area.x; px < area.right(); px++)
			if (src[px - x])
				put(px, py, c, src[px - x]);
	}
}

void Canvas::fill_path(const Path &p, int x, int y, int w, int h, float scale, Color c)
{
	Mask m = p.rasterize(w, h, scale);
	draw_mask(m, x, y, c);
}

void Canvas::line(int x0, int y0, int x1, int y1, int width, Color c)
{
	int l = min(x0, x1) - width, t = min(y0, y1) - width;
	Path p;
	p.stroke(x0 - l, y0 - t, x1 - l, y1 - t, width);
	fill_path(p, l, t, abs(x1 - x0) + 2 * width, abs(y1 - y0) + 2 * width, 1, c);
}

void Canvas::blit(const Image &img, int x, int y)
{
	Rect area = Rect(x, y, img.width, img.height).intersect(clip_);
	for (int py = area.y; py < area.bottom(); py++)
		for (int px = area.x; px < area.right(); px++)
			put(px, py, img.at(px - x, py - y), 255);
}

void Canvas::blit_scaled(const Image &img, Rect dst)
{
	if (img.empty() || dst.empty())
		return;
	Rect area = dst.intersect(clip_);
	for (int py = area.y; py < area.bottom(); py++) {
		int sy = (py - dst.y) * img.height / dst.h;
		for (int px = area.x; px < area.right(); px++)
			put(px, py, img.at((px - dst.x) * img.width / dst.w, sy), 255);
	}
}

}
