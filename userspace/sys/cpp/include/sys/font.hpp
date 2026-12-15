#ifndef SYS_FONT_HPP
#define SYS_FONT_HPP

#include "sys/canvas.hpp"

namespace sys {

enum class Weight { Regular, Medium, Bold };
enum class Align { Left, Center, Right };

class Font {
public:
	bool load(const char *path);
	bool loaded() const { return units_ > 0; }

	int ascent(int size) const { return (int)ceilf_(ascent_ * size / (float)units_); }
	int line_height(int size) const { return (int)ceilf_((ascent_ - descent_ + gap_) * size / (float)units_); }
	int measure(const char *utf8, int size);
	int draw(Canvas &c, int x, int y, const char *utf8, int size, Color color);

private:
	struct Glyph {
		uint32_t id = 0;
		int size = 0;
		int left = 0, top = 0, advance = 0;
		Mask mask;
	};

	static float ceilf_(float v) { return (float)(int)v + ((float)(int)v < v ? 1.0f : 0.0f); }
	static float floorf_(float v) { return (float)(int)v - ((float)(int)v > v ? 1.0f : 0.0f); }
	uint16_t u16(size_t at) const;
	uint32_t u32(size_t at) const;
	size_t table(const char *tag) const;
	uint32_t glyph_index(uint32_t cp) const;
	int advance(uint32_t glyph) const;
	bool outline(uint32_t glyph, Path &p, float scale, float dx, float dy, int depth, float &min_x, float &min_y, float &max_x, float &max_y) const;
	const Glyph &glyph(uint32_t id, int size);

	Vec<uint8_t> data_;
	size_t cmap_ = 0, glyf_ = 0, loca_ = 0, hmtx_ = 0;
	int units_ = 0, long_loca_ = 0, metrics_ = 0;
	int ascent_ = 0, descent_ = 0, gap_ = 0;
	Vec<Glyph> cache_;
	Vec<int> slots_;
};

Font &font(Weight w = Weight::Regular);
bool load_fonts(const char *dir = "/usr/share/fonts");
int text_width(const char *utf8, int size, Weight w = Weight::Regular);
int text_height(int size, Weight w = Weight::Regular);
int draw_text(Canvas &c, int x, int y, const char *utf8, int size, Color color, Weight w = Weight::Regular);
void draw_text_in(Canvas &c, Rect r, const char *utf8, int size, Color color, Weight w = Weight::Regular, Align a = Align::Left);
Str ellipsize(const char *utf8, int size, int max_width, Weight w = Weight::Regular);
uint32_t next_codepoint(const char *&s);

}

#endif
