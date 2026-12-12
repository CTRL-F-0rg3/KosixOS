#ifndef SYS_THEME_HPP
#define SYS_THEME_HPP

#include "sys/base.hpp"

namespace sys {

struct Palette {
	Color background, surface, surface_alt, glass, border, hover, pressed;
	Color text, text_dim, accent, on_accent, danger, warning, success, shadow;
};

struct Metrics {
	int radius = 14;
	int radius_small = 8;
	int spacing = 8;
	int padding = 12;
	int control_height = 32;
	int font = 14;
	int font_small = 12;
	int font_title = 18;
	int blur = 26;
};

struct Theme {
	bool dark = true;
	Palette palette{};
	Metrics metrics{};
	bool animations = true;
	bool shadows = true;
	bool buttons_right = false;

	static Theme dark_theme();
	static Theme light_theme();
	static Theme load(const char *path = "/etc/sys/theme.conf");
	static Theme parse(const char *text);
	Theme &with_accent(Color accent);
};

}

#endif
