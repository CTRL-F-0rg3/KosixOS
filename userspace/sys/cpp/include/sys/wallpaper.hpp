#ifndef SYS_WALLPAPER_HPP
#define SYS_WALLPAPER_HPP

#include "sys/canvas.hpp"

namespace sys {

enum class Fit { Fill, Contain, Stretch, Center, Tile };

bool decode_image(const uint8_t *data, size_t size, Image &out);
bool load_image(const char *path, Image &out);
bool inflate_zlib(const uint8_t *data, size_t size, Vec<uint8_t> &out);

Image resize(const Image &img, int w, int h);
Image fit_image(const Image &img, int w, int h, Fit mode, Color background);

Image gradient_linear(int w, int h, Color from, Color to, float angle_deg);
Image gradient_radial(int w, int h, Color inner, Color outer, float cx = 0.5f, float cy = 0.35f);
Image gradient_mesh(int w, int h, Color tl, Color tr, Color br, Color bl);
Image night_sky(int w, int h, uint32_t seed);
Image nebula_sky(int w, int h, uint32_t seed);
void darken(Image &img, int amount);
Image crossfade(const Image &a, const Image &b, int t255);

struct Wallpaper {
	enum class Kind { Solid, Linear, Radial, Mesh, Night, Nebula, File } kind = Kind::Night;
	Color colors[4] = {rgb(0x100C1C), rgb(0x2B1B54), rgb(0x0E3B4A), rgb(0x120B24)};
	float angle = 180;
	uint32_t seed = 7;
	Str path;
	Fit fit = Fit::Fill;
	Color background = rgb(0x100C1C);
	int dim = 0;

	static Wallpaper parse(const char *text);
	static Wallpaper load(const char *path = "/etc/sys/wallpaper.conf");
	bool set_source(const char *spec);
	Image render(int w, int h) const;
};

}

#endif
