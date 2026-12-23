#include "sys/font.hpp"

namespace sys {

static constexpr int CACHE_SLOTS = 4096;

uint32_t next_codepoint(const char *&s)
{
	const unsigned char *p = (const unsigned char *)s;
	uint32_t c = *p;
	int extra = c >= 0xF0 ? 3 : c >= 0xE0 ? 2 : c >= 0xC0 ? 1 : 0;
	c &= extra == 3 ? 0x07 : extra == 2 ? 0x0F : extra == 1 ? 0x1F : 0x7F;
	p++;
	for (int i = 0; i < extra && (*p & 0xC0) == 0x80; i++, p++)
		c = c << 6 | (*p & 0x3F);
	s = (const char *)p;
	return c;
}

uint16_t Font::u16(size_t at) const { return at + 2 <= data_.size() ? (uint16_t)(data_[at] << 8 | data_[at + 1]) : 0; }
uint32_t Font::u32(size_t at) const { return (uint32_t)u16(at) << 16 | u16(at + 2); }

size_t Font::table(const char *tag) const
{
	int count = u16(4);
	for (int i = 0; i < count; i++) {
		size_t rec = 12 + (size_t)i * 16;
		if (rec + 16 <= data_.size() && memcmp(&data_[rec], tag, 4) == 0)
			return u32(rec + 8);
	}
	return 0;
}

bool Font::load(const char *path)
{
	bool ok;
	data_ = read_bytes(path, &ok);
	if (!ok || data_.size() < 12)
		return false;
	size_t head = table("head"), hhea = table("hhea"), cmap = table("cmap");
	glyf_ = table("glyf");
	loca_ = table("loca");
	hmtx_ = table("hmtx");
	if (!head || !hhea || !cmap || !glyf_ || !loca_ || !hmtx_)
		return false;
	units_ = u16(head + 18);
	long_loca_ = (int16_t)u16(head + 50);
	ascent_ = (int16_t)u16(hhea + 4);
	descent_ = (int16_t)u16(hhea + 6);
	gap_ = (int16_t)u16(hhea + 8);
	metrics_ = u16(hhea + 34);
	int subtables = u16(cmap + 2);
	for (int i = 0; i < subtables; i++) {
		size_t rec = cmap + 4 + (size_t)i * 8;
		int platform = u16(rec), encoding = u16(rec + 2);
		size_t sub = cmap + u32(rec + 4);
		int format = u16(sub);
		bool unicode = platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10));
		if (unicode && (format == 12 || (format == 4 && cmap_ == 0)))
			cmap_ = sub;
	}
	slots_.resize(CACHE_SLOTS, -1);
	return cmap_ != 0 && units_ > 0;
}

uint32_t Font::glyph_index(uint32_t cp) const
{
	if (u16(cmap_) == 12) {
		uint32_t groups = u32(cmap_ + 12);
		for (uint32_t lo = 0, hi = groups; lo < hi;) {
			uint32_t mid = (lo + hi) / 2;
			size_t g = cmap_ + 16 + (size_t)mid * 12;
			if (cp < u32(g))
				hi = mid;
			else if (cp > u32(g + 4))
				lo = mid + 1;
			else
				return u32(g + 8) + cp - u32(g);
		}
		return 0;
	}
	if (cp > 0xFFFF)
		return 0;
	int segs = u16(cmap_ + 6) / 2;
	size_t ends = cmap_ + 14, starts = ends + segs * 2 + 2, deltas = starts + segs * 2, ranges = deltas + segs * 2;
	for (int i = 0; i < segs; i++) {
		if (cp > u16(ends + i * 2))
			continue;
		uint32_t start = u16(starts + i * 2);
		if (cp < start)
			return 0;
		uint16_t delta = u16(deltas + i * 2), range = u16(ranges + i * 2);
		if (range == 0)
			return (cp + delta) & 0xFFFF;
		uint16_t g = u16(ranges + i * 2 + range + (cp - start) * 2);
		return g ? (g + delta) & 0xFFFF : 0;
	}
	return 0;
}

int Font::advance(uint32_t glyph) const
{
	uint32_t i = glyph < (uint32_t)metrics_ ? glyph : (uint32_t)metrics_ - 1;
	return u16(hmtx_ + (size_t)i * 4);
}

bool Font::outline(uint32_t glyph, Path &p, float scale, float dx, float dy, int depth, float &min_x, float &min_y, float &max_x, float &max_y) const
{
	size_t start = long_loca_ ? u32(loca_ + glyph * 4) : (size_t)u16(loca_ + glyph * 2) * 2;
	size_t end = long_loca_ ? u32(loca_ + glyph * 4 + 4) : (size_t)u16(loca_ + glyph * 2 + 2) * 2;
	if (end <= start || depth > 4)
		return false;
	size_t g = glyf_ + start;
	int contours = (int16_t)u16(g);
	if (contours < 0) {
		size_t at = g + 10;
		bool any = false;
		for (;;) {
			uint16_t flags = u16(at), index = u16(at + 2);
			at += 4;
			float ox, oy;
			if (flags & 1) {
				ox = (int16_t)u16(at), oy = (int16_t)u16(at + 2);
				at += 4;
			} else {
				ox = (int8_t)data_[at], oy = (int8_t)data_[at + 1];
				at += 2;
			}
			at += flags & 8 ? 2 : flags & 0x40 ? 4 : flags & 0x80 ? 8 : 0;
			any |= outline(index, p, scale, dx + ox * scale, dy - oy * scale, depth + 1, min_x, min_y, max_x, max_y);
			if (!(flags & 0x20))
				break;
		}
		return any;
	}
	size_t ends = g + 10;
	int points = contours ? u16(ends + (contours - 1) * 2) + 1 : 0;
	size_t ins = ends + contours * 2;
	size_t at = ins + 2 + u16(ins);
	Vec<uint8_t> flags;
	flags.reserve(points);
	while ((int)flags.size() < points) {
		uint8_t f = data_[at++];
		flags.push(f);
		if (f & 8)
			for (int r = data_[at++]; r > 0 && (int)flags.size() < points; r--)
				flags.push(f);
	}
	Vec<float> xs, ys;
	xs.resize(points), ys.resize(points);
	int v = 0;
	for (int i = 0; i < points; i++) {
		uint8_t f = flags[i];
		if (f & 2) {
			int d = data_[at++];
			v += f & 16 ? d : -d;
		} else if (!(f & 16)) {
			v += (int16_t)u16(at);
			at += 2;
		}
		xs[i] = dx + v * scale;
	}
	v = 0;
	for (int i = 0; i < points; i++) {
		uint8_t f = flags[i];
		if (f & 4) {
			int d = data_[at++];
			v += f & 32 ? d : -d;
		} else if (!(f & 32)) {
			v += (int16_t)u16(at);
			at += 2;
		}
		ys[i] = dy - v * scale;
	}
	for (int i = 0; i < points; i++) {
		min_x = min(min_x, xs[i]), max_x = max(max_x, xs[i]);
		min_y = min(min_y, ys[i]), max_y = max(max_y, ys[i]);
	}
	int first = 0;
	for (int c = 0; c < contours; c++) {
		int last = u16(ends + c * 2);
		int n = last - first + 1;
		if (n < 2) {
			first = last + 1;
			continue;
		}
		auto on = [&](int k) { return flags[first + k] & 1; };
		auto X = [&](int k) { return xs[first + k]; };
		auto Y = [&](int k) { return ys[first + k]; };
		int s = 0;
		while (s < n && !on(s))
			s++;
		float sx, sy;
		if (s == n) {
			sx = (X(0) + X(1)) / 2, sy = (Y(0) + Y(1)) / 2;
			s = 0;
		} else {
			sx = X(s), sy = Y(s);
		}
		p.move(sx, sy);
		float cx = 0, cy = 0;
		bool pending = false;
		for (int k = 1; k <= n; k++) {
			int i = (s + k) % n;
			float px = X(i), py = Y(i);
			if (on(i)) {
				if (pending)
					p.quad(cx, cy, px, py);
				else
					p.line(px, py);
				pending = false;
			} else {
				if (pending)
					p.quad(cx, cy, (cx + px) / 2, (cy + py) / 2);
				cx = px, cy = py;
				pending = true;
			}
		}
		if (pending)
			p.quad(cx, cy, sx, sy);
		p.close();
		first = last + 1;
	}
	return points > 0;
}

const Font::Glyph &Font::glyph(uint32_t id, int size)
{
	uint32_t key = (id * 2654435761u) ^ (uint32_t)size * 40503u;
	for (int probe = 0; probe < CACHE_SLOTS; probe++) {
		int &slot = slots_[(key + probe) % CACHE_SLOTS];
		if (slot >= 0 && cache_[slot].id == id && cache_[slot].size == size)
			return cache_[slot];
		if (slot < 0) {
			float scale = size / (float)units_;
			Glyph g;
			g.id = id, g.size = size;
			g.advance = (int)(advance(id) * scale + 0.5f);
			Path probe_path;
			float x0 = 1e9f, y0 = 1e9f, x1 = -1e9f, y1 = -1e9f;
			if (outline(id, probe_path, scale, 0, 0, 0, x0, y0, x1, y1) && x1 > x0) {
				g.left = (int)floorf_(x0);
				g.top = (int)floorf_(y0);
				Path shifted;
				float a = 0, b = 0, c = 0, d = 0;
				outline(id, shifted, scale, (float)-g.left, (float)-g.top, 0, a, b, c, d);
				g.mask = shifted.rasterize((int)(x1 - g.left) + 2, (int)(y1 - g.top) + 2, 1);
			}
			slot = (int)cache_.size();
			cache_.push(static_cast<Glyph &&>(g));
			return cache_[slot];
		}
	}
	return cache_[0];
}

int Font::measure(const char *s, int size)
{
	int w = 0;
	while (*s)
		w += glyph(glyph_index(next_codepoint(s)), size).advance;
	return w;
}

int Font::draw(Canvas &c, int x, int y, const char *s, int size, Color color)
{
	int base = y + ascent(size);
	while (*s) {
		const Glyph &g = glyph(glyph_index(next_codepoint(s)), size);
		if (!g.mask.data.empty())
			c.draw_mask(g.mask, x + g.left, base + g.top, color);
		x += g.advance;
	}
	return x;
}

static Font g_fonts[3];

Font &font(Weight w) { return g_fonts[(int)w]; }

bool load_fonts(const char *dir)
{
	const char *names[] = {"NotoSans-Regular.ttf", "NotoSans-Medium.ttf", "NotoSans-Bold.ttf"};
	bool ok = true;
	for (int i = 0; i < 3; i++) {
		Str path = Str::format("%s/%s", dir, names[i]);
		ok &= g_fonts[i].load(path.c_str());
	}
	return ok;
}

int text_width(const char *s, int size, Weight w) { return font(w).measure(s, size); }
int text_height(int size, Weight w) { return font(w).line_height(size); }
int draw_text(Canvas &c, int x, int y, const char *s, int size, Color color, Weight w) { return font(w).draw(c, x, y, s, size, color); }

void draw_text_in(Canvas &c, Rect r, const char *s, int size, Color color, Weight w, Align a)
{
	Str fitted = ellipsize(s, size, r.w, w);
	int tw = text_width(fitted.c_str(), size, w);
	int x = a == Align::Left ? r.x : a == Align::Center ? r.x + (r.w - tw) / 2 : r.right() - tw;
	draw_text(c, x, r.y + (r.h - text_height(size, w)) / 2, fitted.c_str(), size, color, w);
}

Str ellipsize(const char *s, int size, int max_width, Weight w)
{
	if (text_width(s, size, w) <= max_width)
		return Str(s);
	const char *dots = "…";
	int budget = max_width - text_width(dots, size, w);
	Str out;
	const char *p = s;
	while (*p) {
		const char *q = p;
		next_codepoint(q);
		Str next = out;
		next.append(p, (size_t)(q - p));
		if (text_width(next.c_str(), size, w) > budget)
			break;
		out = next;
		p = q;
	}
	return out.append(dots);
}

}
