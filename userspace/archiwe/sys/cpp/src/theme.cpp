#include "sys/theme.hpp"

namespace sys {

static constexpr Color ACCENT = rgb(0x8B5CF6);

Theme Theme::dark_theme()
{
	Theme t;
	t.dark = true;
	t.palette = {rgb(0x100C1C), rgb(0x2A2240), rgb(0x221B36), rgba(0x1E, 0x18, 0x30, 0xC8), rgba(255, 255, 255, 0x40),
		     rgba(255, 255, 255, 0x1C), rgba(255, 255, 255, 0x30), rgb(0xF0ECFA), rgb(0xA8A0C0), ACCENT, rgb(0xFFFFFF),
		     rgb(0xFF5F57), rgb(0xFEBC2E), rgb(0x28C840), rgba(0, 0, 0, 0x90)};
	return t;
}

Theme Theme::light_theme()
{
	Theme t;
	t.dark = false;
	t.palette = {rgb(0xE9E6F2), rgb(0xFFFFFF), rgb(0xF3F1F8), rgba(0xFA, 0xF8, 0xFF, 0xC8), rgba(0x20, 0x10, 0x40, 0x30),
		     rgba(0x20, 0x10, 0x40, 0x14), rgba(0x20, 0x10, 0x40, 0x26), rgb(0x1E1830), rgb(0x6A6480), ACCENT, rgb(0xFFFFFF),
		     rgb(0xE5484D), rgb(0xD99A00), rgb(0x1F9D3A), rgba(0x20, 0x10, 0x40, 0x50)};
	return t;
}

Theme &Theme::with_accent(Color accent)
{
	palette.accent = accent;
	palette.on_accent = luma(accent) > 160 ? rgb(0x1E1830) : rgb(0xFFFFFF);
	return *this;
}

static bool truthy(const Str &v, bool fallback)
{
	if (v == "true" || v == "yes" || v == "on" || v == "1" || v == "tak")
		return true;
	if (v == "false" || v == "no" || v == "off" || v == "0" || v == "nie")
		return false;
	return fallback;
}

Theme Theme::parse(const char *text)
{
	Vec<KeyValue> kv = parse_config(text);
	Theme t = dark_theme();
	for (const KeyValue &e : kv)
		if (e.key == "mode" && (e.value == "light" || e.value == "jasny"))
			t = light_theme();
	for (const KeyValue &e : kv) {
		const char *v = e.value.c_str();
		if (e.key == "accent")
			t.with_accent(parse_color(v, t.palette.accent));
		else if (e.key == "radius")
			t.metrics.radius = atoi(v);
		else if (e.key == "blur")
			t.metrics.blur = atoi(v);
		else if (e.key == "font")
			t.metrics.font = atoi(v);
		else if (e.key == "animations")
			t.animations = truthy(e.value, t.animations);
		else if (e.key == "shadows")
			t.shadows = truthy(e.value, t.shadows);
		else if (e.key == "buttons")
			t.buttons_right = e.value == "right";
	}
	return t;
}

Theme Theme::load(const char *path)
{
	bool ok;
	Str text = read_file(path, &ok);
	return ok ? parse(text.c_str()) : dark_theme();
}

}
