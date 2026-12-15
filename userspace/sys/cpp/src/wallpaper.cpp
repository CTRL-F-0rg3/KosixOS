#include <math.h>

#include "sys/wallpaper.hpp"

namespace sys {

static constexpr size_t MAX_PIXELS = 8192u * 8192u;

static uint32_t argb(uint8_t r, uint8_t g, uint8_t b, uint8_t a = 255) { return (uint32_t)a << 24 | (uint32_t)r << 16 | (uint32_t)g << 8 | b; }
static uint32_t be32(const uint8_t *p) { return (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[2] << 8 | p[3]; }
static uint32_t le32(const uint8_t *p) { return (uint32_t)p[3] << 24 | (uint32_t)p[2] << 16 | (uint32_t)p[1] << 8 | p[0]; }

static bool sized(Image &out, size_t w, size_t h)
{
	if (w == 0 || h == 0 || w * h > MAX_PIXELS)
		return false;
	out = Image((int)w, (int)h, 0);
	return true;
}

static bool decode_qoi(const uint8_t *d, size_t n, Image &out)
{
	if (n < 22 || !sized(out, be32(d + 4), be32(d + 8)))
		return false;
	uint8_t seen[64][4] = {}, px[4] = {0, 0, 0, 255};
	size_t at = 14, total = out.pixels.size();
	for (size_t i = 0; i < total;) {
		if (at >= n)
			return false;
		uint8_t b = d[at++];
		int run = 1;
		if (b == 0xFE && at + 3 <= n) {
			memcpy(px, d + at, 3), at += 3;
		} else if (b == 0xFF && at + 4 <= n) {
			memcpy(px, d + at, 4), at += 4;
		} else if ((b >> 6) == 0) {
			memcpy(px, seen[b & 63], 4);
		} else if ((b >> 6) == 1) {
			px[0] += ((b >> 4) & 3) - 2, px[1] += ((b >> 2) & 3) - 2, px[2] += (b & 3) - 2;
		} else if ((b >> 6) == 2 && at < n) {
			uint8_t nb = d[at++];
			int dg = (b & 63) - 32;
			px[0] += dg - 8 + (nb >> 4), px[1] += dg, px[2] += dg - 8 + (nb & 15);
		} else if ((b >> 6) == 3) {
			run = (b & 63) + 1;
		}
		memcpy(seen[(px[0] * 3 + px[1] * 5 + px[2] * 7 + px[3] * 11) % 64], px, 4);
		for (; run > 0 && i < total; run--)
			out.pixels[i++] = argb(px[0], px[1], px[2], px[3]);
	}
	return true;
}

static bool decode_bmp(const uint8_t *d, size_t n, Image &out)
{
	if (n < 54)
		return false;
	uint32_t offset = le32(d + 10);
	int32_t w = (int32_t)le32(d + 18), h = (int32_t)le32(d + 22);
	int bits = d[28] | d[29] << 8;
	if ((bits != 24 && bits != 32) || w <= 0 || h == 0 || !sized(out, (size_t)w, (size_t)abs(h)))
		return false;
	int bytes = bits / 8;
	size_t stride = ((size_t)w * bytes + 3) / 4 * 4;
	for (int y = 0; y < out.height; y++) {
		int sy = h > 0 ? out.height - 1 - y : y;
		size_t row = offset + (size_t)sy * stride;
		if (row + (size_t)w * bytes > n)
			return false;
		for (int x = 0; x < w; x++) {
			const uint8_t *p = d + row + (size_t)x * bytes;
			out.pixels[(size_t)y * w + x] = argb(p[2], p[1], p[0], bytes == 4 && p[3] ? p[3] : 255);
		}
	}
	return true;
}

static bool decode_ppm(const uint8_t *d, size_t n, Image &out)
{
	bool gray = d[1] == '5';
	size_t at = 2;
	int fields[3] = {};
	for (int &f : fields) {
		while (at < n && (d[at] == ' ' || d[at] == '\n' || d[at] == '\r' || d[at] == '\t' || d[at] == '#')) {
			if (d[at] == '#')
				while (at < n && d[at] != '\n')
					at++;
			else
				at++;
		}
		while (at < n && d[at] >= '0' && d[at] <= '9')
			f = f * 10 + (d[at++] - '0');
	}
	at++;
	int bytes = gray ? 1 : 3;
	if (fields[2] <= 0 || fields[2] > 255 || !sized(out, (size_t)fields[0], (size_t)fields[1]))
		return false;
	if (at + out.pixels.size() * bytes > n)
		return false;
	for (size_t i = 0; i < out.pixels.size(); i++) {
		const uint8_t *p = d + at + i * bytes;
		auto s = [&](int k) { return (uint8_t)(p[gray ? 0 : k] * 255 / fields[2]); };
		out.pixels[i] = argb(s(0), s(1), s(2));
	}
	return true;
}

static uint8_t paeth(uint8_t a, uint8_t b, uint8_t c)
{
	int p = a + b - c, pa = abs(p - a), pb = abs(p - b), pc = abs(p - c);
	return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}

static bool decode_png(const uint8_t *d, size_t n, Image &out)
{
	size_t at = 8;
	uint32_t w = 0, h = 0;
	int depth = 0, color = -1, interlace = 0;
	uint8_t palette[256][4];
	for (auto &p : palette)
		p[0] = p[1] = p[2] = 0, p[3] = 255;
	Vec<uint8_t> idat;
	while (at + 8 <= n) {
		uint32_t len = be32(d + at);
		const uint8_t *kind = d + at + 4, *body = d + at + 8;
		if (at + 12 + len > n)
			return false;
		if (!memcmp(kind, "IHDR", 4) && len >= 13) {
			w = be32(body), h = be32(body + 4), depth = body[8], color = body[9], interlace = body[12];
		} else if (!memcmp(kind, "PLTE", 4)) {
			for (uint32_t i = 0; i < len / 3 && i < 256; i++)
				palette[i][0] = body[i * 3], palette[i][1] = body[i * 3 + 1], palette[i][2] = body[i * 3 + 2];
		} else if (!memcmp(kind, "tRNS", 4) && color == 3) {
			for (uint32_t i = 0; i < len && i < 256; i++)
				palette[i][3] = body[i];
		} else if (!memcmp(kind, "IDAT", 4)) {
			for (uint32_t i = 0; i < len; i++)
				idat.push(body[i]);
		} else if (!memcmp(kind, "IEND", 4)) {
			break;
		}
		at += 12 + len;
	}
	if (interlace || (depth != 8 && depth != 16 && !(color == 3 && depth <= 8)) || !sized(out, w, h))
		return false;
	int channels = color == 0 || color == 3 ? 1 : color == 2 ? 3 : color == 4 ? 2 : 4;
	size_t stride = ((size_t)w * channels * depth + 7) / 8;
	size_t bpp = max<size_t>(1, (size_t)channels * depth / 8);
	Vec<uint8_t> raw;
	if (!inflate_zlib(idat.data(), idat.size(), raw) || raw.size() < h * (stride + 1))
		return false;
	Vec<uint8_t> prev, cur;
	prev.resize(stride, 0);
	cur.resize(stride, 0);
	for (uint32_t y = 0; y < h; y++) {
		const uint8_t *src = &raw[y * (stride + 1)];
		uint8_t filter = src[0];
		for (size_t x = 0; x < stride; x++) {
			uint8_t a = x >= bpp ? cur[x - bpp] : 0, b = prev[x], c = x >= bpp ? prev[x - bpp] : 0;
			uint8_t v = src[1 + x];
			cur[x] = filter == 1 ? v + a : filter == 2 ? v + b : filter == 3 ? v + (uint8_t)((a + b) / 2) : filter == 4 ? v + paeth(a, b, c) : v;
		}
		for (uint32_t x = 0; x < w; x++) {
			auto s = [&](int ch) -> uint8_t {
				if (depth == 16)
					return cur[((size_t)x * channels + ch) * 2];
				if (depth == 8)
					return cur[(size_t)x * channels + ch];
				size_t bit = ((size_t)x * channels + ch) * depth;
				return (cur[bit / 8] >> (8 - depth - bit % 8)) & ((1 << depth) - 1);
			};
			uint32_t px;
			switch (color) {
			case 3: {
				uint8_t *p = palette[s(0)];
				px = argb(p[0], p[1], p[2], p[3]);
				break;
			}
			case 0:
				px = argb(s(0), s(0), s(0));
				break;
			case 4:
				px = argb(s(0), s(0), s(0), s(1));
				break;
			case 2:
				px = argb(s(0), s(1), s(2));
				break;
			default:
				px = argb(s(0), s(1), s(2), s(3));
			}
			out.pixels[(size_t)y * w + x] = px;
		}
		swap(prev, cur);
	}
	return true;
}

bool decode_image(const uint8_t *d, size_t n, Image &out)
{
	if (n >= 8 && !memcmp(d, "\x89PNG\r\n\x1a\n", 8))
		return decode_png(d, n, out);
	if (n >= 4 && !memcmp(d, "qoif", 4))
		return decode_qoi(d, n, out);
	if (n >= 2 && d[0] == 'B' && d[1] == 'M')
		return decode_bmp(d, n, out);
	if (n >= 2 && d[0] == 'P' && (d[1] == '6' || d[1] == '5'))
		return decode_ppm(d, n, out);
	return false;
}

bool load_image(const char *path, Image &out)
{
	bool ok;
	Vec<uint8_t> data = read_bytes(path, &ok);
	return ok && decode_image(data.data(), data.size(), out);
}

static uint32_t lerp_px(uint32_t a, uint32_t b, uint32_t t)
{
	uint32_t out = 0;
	for (int s = 0; s < 32; s += 8)
		out |= ((((a >> s) & 0xFF) * (256 - t) + ((b >> s) & 0xFF) * t) >> 8) << s;
	return out;
}

Image resize(const Image &img, int w, int h)
{
	Image out(w, h);
	for (int y = 0; y < h; y++) {
		float fy = max(0.0f, (y + 0.5f) * img.height / h - 0.5f);
		int y0 = min((int)fy, img.height - 1), y1 = min(y0 + 1, img.height - 1);
		uint32_t ty = (uint32_t)((fy - y0) * 256);
		for (int x = 0; x < w; x++) {
			float fx = max(0.0f, (x + 0.5f) * img.width / w - 0.5f);
			int x0 = min((int)fx, img.width - 1), x1 = min(x0 + 1, img.width - 1);
			uint32_t tx = (uint32_t)((fx - x0) * 256);
			out.pixels[(size_t)y * w + x] = lerp_px(lerp_px(img.at(x0, y0), img.at(x1, y0), tx), lerp_px(img.at(x0, y1), img.at(x1, y1), tx), ty);
		}
	}
	return out;
}

static void place(Image &dst, const Image &src, int x, int y)
{
	for (int row = 0; row < src.height; row++)
		for (int col = 0; col < src.width; col++) {
			int tx = x + col, ty = y + row;
			if (tx >= 0 && ty >= 0 && tx < dst.width && ty < dst.height)
				dst.pixels[(size_t)ty * dst.width + tx] = src.at(col, row);
		}
}

Image fit_image(const Image &img, int w, int h, Fit mode, Color background)
{
	Image out(w, h, background | 0xFF000000u);
	long long iw = max(img.width, 1), ih = max(img.height, 1);
	switch (mode) {
	case Fit::Stretch:
		return resize(img, w, h);
	case Fit::Fill: {
		long long cover = max((long long)w * ih, (long long)h * iw);
		Image scaled = resize(img, max((int)(cover / ih), w), max((int)(cover / iw), h));
		place(out, scaled, (w - scaled.width) / 2, (h - scaled.height) / 2);
		break;
	}
	case Fit::Contain: {
		long long contain = min((long long)w * ih, (long long)h * iw);
		Image scaled = resize(img, max((int)(contain / ih), 1), max((int)(contain / iw), 1));
		place(out, scaled, (w - scaled.width) / 2, (h - scaled.height) / 2);
		break;
	}
	case Fit::Center:
		place(out, img, (w - img.width) / 2, (h - img.height) / 2);
		break;
	case Fit::Tile:
		for (int y = 0; y < h; y += max(img.height, 1))
			for (int x = 0; x < w; x += max(img.width, 1))
				place(out, img, x, y);
		break;
	}
	return out;
}

static const int BAYER[16] = {0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5};

static uint32_t dithered(float r, float g, float b, int x, int y)
{
	float d = (BAYER[(y & 3) * 4 + (x & 3)] - 7.5f) / 16.0f;
	auto ch = [&](float v) { return (uint32_t)clamp((int)(v + d + 0.5f), 0, 255); };
	return 0xFF000000u | ch(r) << 16 | ch(g) << 8 | ch(b);
}

static float channel(Color c, int s) { return (float)((c >> s) & 0xFF); }

static uint32_t blend_at(Color a, Color b, float t, int x, int y)
{
	t = clamp(t, 0.0f, 1.0f);
	return dithered(channel(a, 16) + (channel(b, 16) - channel(a, 16)) * t, channel(a, 8) + (channel(b, 8) - channel(a, 8)) * t,
			channel(a, 0) + (channel(b, 0) - channel(a, 0)) * t, x, y);
}

Image gradient_linear(int w, int h, Color from, Color to, float angle)
{
	Image img(w, h);
	float a = angle * 3.14159265f / 180, dx = sinf(a), dy = -cosf(a);
	float half = (fabsf(dx) * w + fabsf(dy) * h) / 2;
	for (int y = 0; y < h; y++)
		for (int x = 0; x < w; x++) {
			float d = ((x - w / 2.0f) * dx + (y - h / 2.0f) * dy) / max(half, 1.0f);
			img.pixels[(size_t)y * w + x] = blend_at(from, to, (d + 1) / 2, x, y);
		}
	return img;
}

Image gradient_radial(int w, int h, Color inner, Color outer, float cx, float cy)
{
	Image img(w, h);
	float reach = sqrtf((float)w * w + (float)h * h) * 0.6f;
	for (int y = 0; y < h; y++)
		for (int x = 0; x < w; x++) {
			float fx = x - cx * w, fy = y - cy * h;
			img.pixels[(size_t)y * w + x] = blend_at(inner, outer, sqrtf(fx * fx + fy * fy) / reach, x, y);
		}
	return img;
}

Image gradient_mesh(int w, int h, Color tl, Color tr, Color br, Color bl)
{
	Image img(w, h);
	for (int y = 0; y < h; y++) {
		float ty = (float)y / max(h - 1, 1);
		for (int x = 0; x < w; x++) {
			float tx = (float)x / max(w - 1, 1);
			float c[3];
			for (int k = 0; k < 3; k++) {
				int s = 16 - k * 8;
				float top = channel(tl, s) + (channel(tr, s) - channel(tl, s)) * tx;
				float bottom = channel(bl, s) + (channel(br, s) - channel(bl, s)) * tx;
				c[k] = top + (bottom - top) * ty;
			}
			img.pixels[(size_t)y * w + x] = dithered(c[0], c[1], c[2], x, y);
		}
	}
	return img;
}

static void add_light(uint32_t &px, Color c, float a)
{
	uint32_t out = 0xFF000000u;
	for (int s = 0; s < 24; s += 8)
		out |= (uint32_t)min(255.0f, ((px >> s) & 0xFF) + ((c >> s) & 0xFF) * a) << s;
	px = out;
}

Image night_sky(int w, int h, uint32_t seed)
{
	Image img = gradient_linear(w, h, rgb(0x07061A), rgb(0x2B1B54), 180);
	uint32_t rng = seed * 2654435761u | 1;
	auto next = [&]() {
		rng ^= rng << 13, rng ^= rng >> 17, rng ^= rng << 5;
		return rng;
	};
	for (int i = 0; i < w * h / 2600; i++) {
		int x = (int)(next() % (uint32_t)w), y = (int)(next() % (uint32_t)(h * 3 / 4));
		add_light(img.pixels[(size_t)y * w + x], rgb(0xFFFFFF), (60 + next() % 195) / 255.0f);
	}
	float phase = (seed % 1000) / 160.0f;
	Color glows[2] = {rgb(0x35E0B0), rgb(0x8B5CF6)};
	for (int i = 0; i < 2; i++) {
		float base = h * (0.26f + 0.1f * i), freq = 0.0035f + 0.0012f * i;
		for (int x = 0; x < w; x++) {
			float cy = base + 60 * sinf(x * freq + phase + i * 2) + 20 * sinf(x * freq * 2.7f + phase);
			float thick = 40 + 25 * sinf(x * freq * 1.6f + phase * 0.7f);
			float edge = 1 - fabsf((float)x / w * 2 - 1) * 0.7f;
			for (int y = max(0, (int)(cy - thick * 3)); y < min(h, (int)(cy + thick)); y++) {
				float dd = y - cy;
				float fall = dd < 0 ? 1 + dd / (thick * 3) : 1 - dd / thick;
				if (fall > 0)
					add_light(img.pixels[(size_t)y * w + x], glows[i], fall * fall * 150 / 255.0f * edge);
			}
		}
	}
	Color layers[2] = {rgb(0x1A1436), rgb(0x0B0918)};
	for (int l = 0; l < 2; l++) {
		float s = (seed % 97) + l * 3.0f;
		for (int x = 0; x < w; x++) {
			float top = h * (0.74f + 0.1f * l) + (38 - l * 8) * sinf(x * (0.004f + l * 0.002f) + s) + (16 - l * 4) * sinf(x * (0.013f + l * 0.006f) + s * 2);
			for (int y = max(0, (int)top); y < h; y++)
				img.pixels[(size_t)y * w + x] = layers[l];
		}
	}
	return img;
}

namespace nebula {

static const float BAYER[16] = {0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5};
static const float STAR_COLORS[4][3] = {{219, 234, 254}, {248, 250, 252}, {254, 243, 199}, {199, 210, 254}};
static const float SHADE[3] = {3, 5, 12};

struct Dust {
	float x, y, r, color[3], a;
};

static const Dust DUST[3] = {
	{0.34f, 0.545f, 0.36f, {96, 165, 250}, 0.07f},
	{0.62f, 0.40f, 0.38f, {167, 139, 250}, 0.06f},
	{0.48f, 0.495f, 0.28f, {253, 230, 138}, 0.045f},
};

struct Rgb {
	float c[3];
};

static float hash(int x, int y, uint32_t seed)
{
	uint32_t h = (uint32_t)x * 0x27D4EB2Du ^ (uint32_t)y * 0x165667B1u ^ seed * 0x9E3779B9u;
	h ^= h >> 15;
	h *= 0x85EBCA6Bu;
	h ^= h >> 13;
	h *= 0xC2B2AE35u;
	h ^= h >> 16;
	return (float)(h >> 8) / 16777216.0f;
}

static float noise(float x, float y, uint32_t seed)
{
	float fx0 = floorf(x), fy0 = floorf(y);
	float fx = x - fx0, fy = y - fy0;
	int ix = (int)fx0, iy = (int)fy0;
	float ux = fx * fx * (3.0f - 2.0f * fx);
	float uy = fy * fy * (3.0f - 2.0f * fy);
	float a = hash(ix, iy, seed), b = hash(ix + 1, iy, seed);
	float c = hash(ix, iy + 1, seed), d = hash(ix + 1, iy + 1, seed);
	return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy;
}

static float fbm(float x, float y, int octaves, uint32_t seed)
{
	float value = 0, amp = 0.5f, freq = 1;
	for (int i = 0; i < octaves; i++) {
		value += amp * noise(x * freq, y * freq, seed);
		freq *= 2.03f;
		amp *= 0.5f;
	}
	return value;
}

static Rgb texel(float nx, float ny, uint32_t seed)
{
	float diag = nx * 0.78f + ny * 0.62f - 0.72f;
	float band = expf(-(diag * diag) * 10.5f);
	float wx = fbm(nx * 3.2f + 1.4f, ny * 3.2f + 2.1f, 4, seed);
	float wy = fbm(nx * 3.2f + 5.2f, ny * 3.2f + 1.3f, 4, seed);
	float main_cloud = fbm(nx * 4.5f + wx * 1.45f, ny * 4.5f + wy * 1.45f, 5, seed);
	float detail = fbm(nx * 9.0f - wy * 1.1f, ny * 9.0f + wx * 1.1f, 4, seed);
	float lane_raw = fbm(nx * 5.2f + wx * 1.8f + 3.1f, ny * 5.2f + wy * 1.8f - 1.7f, 4, seed);
	float lane = max(0.0f, 1.0f - powf(max(0.0f, lane_raw - 0.46f) * 2.6f, 1.6f));
	float density = max(0.0f, (main_cloud * 0.72f + detail * 0.28f) - 0.34f) * band * 1.9f;
	float glow = powf(min(1.0f, density), 1.35f) * lane;
	float core = powf(max(0.0f, glow - 0.38f) / 0.62f, 1.8f);
	float tint = noise(nx * 3.5f + 2.0f, ny * 3.5f + 4.0f, seed);
	float r = 6.0f + nx * 5.0f + glow * 34.0f + glow * tint * 36.0f + core * 52.0f;
	float g = 10.0f + (1.0f - ny) * 7.0f + glow * 54.0f + core * 44.0f;
	float b = 22.0f + nx * 10.0f + glow * 105.0f + glow * (1.0f - tint) * 24.0f + core * 36.0f;
	return {{min(255.0f, r), min(255.0f, g), min(255.0f, b)}};
}

struct Texture {
	int w, h;
	Vec<Rgb> data;

	Texture(int sw, int sh, uint32_t seed)
	{
		w = max(240, (int)(sw * 0.28f));
		h = max(160, (int)(sh * 0.28f));
		for (int y = 0; y < h; y++)
			for (int x = 0; x < w; x++)
				data.push(texel((float)x / w, (float)y / h, seed));
	}

	const Rgb &at(int x, int y) const { return data[(size_t)(clamp(y, 0, h - 1) * w + clamp(x, 0, w - 1))]; }

	Rgb sample(float u, float v) const
	{
		float x0 = floorf(u), y0 = floorf(v);
		float fx = u - x0, fy = v - y0;
		int ix = (int)x0, iy = (int)y0;
		const Rgb &a = at(ix, iy), &b = at(ix + 1, iy), &c = at(ix, iy + 1), &d = at(ix + 1, iy + 1);
		Rgb out;
		for (int i = 0; i < 3; i++) {
			float top = a.c[i] + (b.c[i] - a.c[i]) * fx;
			float bottom = c.c[i] + (d.c[i] - c.c[i]) * fx;
			out.c[i] = top + (bottom - top) * fy;
		}
		return out;
	}
};

struct Rng {
	uint32_t s;

	float unit()
	{
		s ^= s << 13;
		s ^= s >> 17;
		s ^= s << 5;
		return (float)(s >> 8) / 16777216.0f;
	}
};

static uint32_t pack(const Rgb &c, int x, int y)
{
	float d = (BAYER[(y & 3) * 4 + (x & 3)] - 7.5f) / 16.0f;
	auto ch = [&](float v) { return (uint32_t)clamp(v + d + 0.5f, 0.0f, 255.0f); };
	return 0xFF000000u | ch(c.c[0]) << 16 | ch(c.c[1]) << 8 | ch(c.c[2]);
}

static void over(uint32_t &dst, const float c[3], float a)
{
	if (a <= 0)
		return;
	a = min(a, 1.0f);
	float d[3] = {(float)((dst >> 16) & 0xFF), (float)((dst >> 8) & 0xFF), (float)(dst & 0xFF)};
	auto ch = [&](int i) { return (uint32_t)(d[i] + (c[i] - d[i]) * a + 0.5f); };
	dst = 0xFF000000u | ch(0) << 16 | ch(1) << 8 | ch(2);
}

static void star(Image &img, float sx, float sy, float size, float alpha, const float color[3], bool halo)
{
	float reach = halo ? size * 5.5f : size + 1.0f;
	int w = img.width, h = img.height;
	int x0 = (int)max(0.0f, sx - reach), x1 = min(w - 1, (int)(sx + reach) + 1);
	int y0 = (int)max(0.0f, sy - reach), y1 = min(h - 1, (int)(sy + reach) + 1);
	float area = min(size * 2.0f, 1.0f);
	for (int y = y0; y <= y1; y++)
		for (int x = x0; x <= x1; x++) {
			float dx = x + 0.5f - sx, dy = y + 0.5f - sy;
			float d = sqrtf(dx * dx + dy * dy);
			uint32_t &px = img.pixels[(size_t)y * w + x];
			if (halo && d < reach)
				over(px, color, alpha * 0.38f * (1.0f - d / reach));
			over(px, color, alpha * clamp(size + 0.5f - d, 0.0f, 1.0f) * area);
		}
}

}

Image nebula_sky(int w, int h, uint32_t seed)
{
	using namespace nebula;
	seed = max(seed, 1u);
	Texture tex(w, h, seed);
	float reach = (float)max(w, h);
	float sx = (float)tex.w / w, sy = (float)tex.h / h;
	Image img(w, h, 0);
	for (int y = 0; y < h; y++)
		for (int x = 0; x < w; x++) {
			Rgb c = tex.sample((x + 0.5f) * sx - 0.5f, (y + 0.5f) * sy - 0.5f);
			for (const Dust &dust : DUST) {
				float dx = x - dust.x * w, dy = y - dust.y * h;
				float rad = reach * dust.r;
				float t = clamp((sqrtf(dx * dx + dy * dy) - rad * 0.05f) / (rad * 0.95f), 0.0f, 1.0f);
				float k = dust.a * (1.0f - t);
				for (int i = 0; i < 3; i++)
					c.c[i] += dust.color[i] * k * (255.0f - c.c[i]) / 255.0f;
			}
			img.pixels[(size_t)y * w + x] = pack(c, x, y);
		}
	Rng rng{seed * 2654435761u | 1};
	for (int i = 0; i < w * h / 7500; i++) {
		float x = rng.unit(), y = rng.unit();
		float diag = x * 0.78f + y * 0.62f - 0.72f;
		float near_band = expf(-(diag * diag) * 9.0f);
		bool bright = rng.unit() < 0.06f + near_band * 0.08f;
		const float *color = STAR_COLORS[min(3, (int)(rng.unit() * 4.0f))];
		float size = bright ? rng.unit() * 1.3f + 1.1f : rng.unit() * 0.9f + 0.35f;
		float base = bright ? 0.55f + rng.unit() * 0.35f : 0.14f + rng.unit() * 0.32f;
		bool halo = bright && rng.unit() < 0.45f;
		float alpha = clamp(base + sinf(rng.unit() * 6.2831855f) * 0.14f, 0.04f, 0.95f);
		star(img, x * w, y * h, size, alpha, color, halo);
	}
	float corner = sqrtf(0.52f * 0.52f * 2.0f);
	for (int y = 0; y < h; y++) {
		float fy = (float)y / h - 0.48f;
		for (int x = 0; x < w; x++) {
			float fx = (float)x / w - 0.52f;
			float t = clamp((sqrtf(fx * fx + fy * fy) / corner - 0.45f) / 0.55f, 0.0f, 1.0f);
			over(img.pixels[(size_t)y * w + x], SHADE, 0.65f * t);
		}
	}
	return img;
}

void darken(Image &img, int amount)
{
	for (uint32_t &p : img.pixels)
		p = mix(p, p & 0xFF000000u, amount);
}

Image crossfade(const Image &a, const Image &b, int t)
{
	Image out = b;
	for (size_t i = 0; i < out.pixels.size() && i < a.pixels.size(); i++)
		out.pixels[i] = mix(a.pixels[i], b.pixels[i], t) | 0xFF000000u;
	return out;
}

bool Wallpaper::set_source(const char *spec)
{
	const char *colon = strchr(spec, ':');
	Str kind = colon ? Str(spec, (size_t)(colon - spec)) : Str(spec);
	const char *rest = colon ? colon + 1 : "";
	while (*rest == ' ')
		rest++;
	Color parsed[4];
	int count = 0;
	for (const char *p = rest; *p && count < 4; p++)
		if (*p == '#')
			parsed[count++] = parse_color(p, 0);
	for (int i = 0; i < count; i++)
		colors[i] = parsed[i];
	if (kind == "solid" && count >= 1)
		this->kind = Kind::Solid;
	else if (kind == "linear" && count >= 2) {
		this->kind = Kind::Linear;
		const char *last = strrchr(rest, ' ');
		angle = last && last[1] != '#' ? (float)atof(last + 1) : 180;
	} else if (kind == "radial" && count >= 2)
		this->kind = Kind::Radial;
	else if (kind == "mesh" && count >= 4)
		this->kind = Kind::Mesh;
	else if (kind == "night") {
		this->kind = Kind::Night;
		seed = (uint32_t)atoi(rest);
	} else if (kind == "nebula") {
		this->kind = Kind::Nebula;
		seed = *rest ? (uint32_t)atoi(rest) : 7;
	} else if (kind == "file") {
		this->kind = Kind::File;
		path = Str(rest);
	} else
		return false;
	return true;
}

Wallpaper Wallpaper::parse(const char *text)
{
	Wallpaper wp;
	for (const KeyValue &e : parse_config(text)) {
		const char *v = e.value.c_str();
		if (e.key == "source")
			wp.set_source(v);
		else if (e.key == "fit")
			wp.fit = e.value == "fit" ? Fit::Contain : e.value == "stretch" ? Fit::Stretch : e.value == "center" ? Fit::Center : e.value == "tile" ? Fit::Tile : Fit::Fill;
		else if (e.key == "background")
			wp.background = parse_color(v, wp.background);
		else if (e.key == "dim")
			wp.dim = atoi(v);
	}
	return wp;
}

Wallpaper Wallpaper::load(const char *path)
{
	bool ok;
	Str text = read_file(path, &ok);
	return ok ? parse(text.c_str()) : Wallpaper();
}

Image Wallpaper::render(int w, int h) const
{
	Image img;
	switch (kind) {
	case Kind::Solid:
		img = Image(w, h, colors[0] | 0xFF000000u);
		break;
	case Kind::Linear:
		img = gradient_linear(w, h, colors[0], colors[1], angle);
		break;
	case Kind::Radial:
		img = gradient_radial(w, h, colors[0], colors[1]);
		break;
	case Kind::Mesh:
		img = gradient_mesh(w, h, colors[0], colors[1], colors[2], colors[3]);
		break;
	case Kind::Nebula:
		img = nebula_sky(w, h, seed);
		break;
	case Kind::File: {
		Image src;
		img = load_image(path.c_str(), src) ? fit_image(src, w, h, fit, background) : night_sky(w, h, seed);
		break;
	}
	default:
		img = night_sky(w, h, seed);
	}
	if (dim > 0)
		darken(img, dim);
	return img;
}

}
