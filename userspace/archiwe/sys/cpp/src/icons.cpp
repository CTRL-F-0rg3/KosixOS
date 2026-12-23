#include "sys/icons.hpp"

namespace sys {

static const char *NAMES[] = {"terminal", "folder", "settings", "power", "apps", "search", "close", "minimize", "maximize", "plus", "wifi",
			      "volume", "battery", "clock", "home", "image", "music", "code", "info", "check", "chevron-left", "chevron-right",
			      "chevron-up", "chevron-down", "bell", "lock", "globe", "text", "monitor", "window", "trash", "game",
			      "play", "pause", "previous", "next", "bluetooth", "usb",
			      "file", "volume-mute", "volume-low", "ethernet"};

const char *icon_name(Icon icon) { return NAMES[(int)icon]; }

Icon icon_by_name(const char *name, Icon fallback)
{
	for (int i = 0; i < (int)Icon::Count; i++)
		if (strcmp(NAMES[i], name) == 0)
			return (Icon)i;
	return fallback;
}

static void gear(Path &p)
{
	p.circle(12, 12, 7);
	for (int i = 0; i < 8; i++) {
		float deg = i * 45.0f;
		auto at = [](float r, float d, float &x, float &y) {
			float a = d * 3.14159265f / 180;
			x = 12 + r * __builtin_cosf(a), y = 12 - r * __builtin_sinf(a);
		};
		float pts[8];
		at(6, deg - 11, pts[0], pts[1]);
		at(10.5f, deg - 8, pts[2], pts[3]);
		at(10.5f, deg + 8, pts[4], pts[5]);
		at(6, deg + 11, pts[6], pts[7]);
		p.polygon(pts, 4);
	}
	p.circle(12, 12, 3, true);
}

static const Color APP_DOTS[] = {0x8B5CF6, 0x6366F1, 0x3B82F6, 0xD946EF, 0xA78BFA, 0x06B6D4, 0xF43F5E, 0xF59E0B, 0x10B981};
static const int APP_DOT_COUNT = sizeof(APP_DOTS) / sizeof(APP_DOTS[0]);

static Path &app_dot(Path &p, int i) { return p.circle(5 + (i % 3) * 7.0f, 5 + (i / 3) * 7.0f, 2.9f); }

Path icon_path(Icon icon)
{
	const float W = 2;
	Path p;
	switch (icon) {
	case Icon::Terminal: {
		float chevron[] = {6.5f, 9, 9.5f, 12, 6.5f, 15};
		p.frame(2, 4, 20, 16, W).polyline(chevron, 3, W).stroke(11.5f, 15.5f, 17, 15.5f, W);
		break;
	}
	case Icon::Folder: {
		float pts[] = {2, 5, 9, 5, 11, 7.5f, 22, 7.5f, 22, 19.5f, 2, 19.5f};
		p.polygon(pts, 6);
		break;
	}
	case Icon::Settings:
		gear(p);
		break;
	case Icon::Power:
		p.arc(12, 13, 7.5f, W, 125, 415).stroke(12, 2.5f, 12, 11, W);
		break;
	case Icon::Apps:
		for (int i = 0; i < APP_DOT_COUNT; i++)
			app_dot(p, i);
		break;
	case Icon::Search:
		p.ring(10, 10, 6.5f, W).stroke(15, 15, 20.5f, 20.5f, 2.5f);
		break;
	case Icon::Close:
		p.stroke(6, 6, 18, 18, W).stroke(18, 6, 6, 18, W);
		break;
	case Icon::Minimize:
		p.stroke(6, 12, 18, 12, W);
		break;
	case Icon::Maximize:
		p.frame(5, 5, 14, 14, W);
		break;
	case Icon::Plus:
		p.stroke(12, 5, 12, 19, W).stroke(5, 12, 19, 12, W);
		break;
	case Icon::Wifi:
		p.arc(12, 19, 15, W, 50, 130).arc(12, 19, 10, W, 50, 130).arc(12, 19, 5, W, 50, 130).circle(12, 19, 1.6f);
		break;
	case Icon::Volume: {
		float pts[] = {3, 9, 7, 9, 12, 4.5f, 12, 19.5f, 7, 15, 3, 15};
		p.polygon(pts, 6).arc(12, 12, 4.5f, W, -50, 50).arc(12, 12, 8.5f, W, -50, 50);
		break;
	}
	case Icon::Battery:
		p.frame(2, 7, 18, 10, W).rect(20, 10, 2, 4).rect(5, 10, 9, 4);
		break;
	case Icon::Clock: {
		float hands[] = {12, 6.5f, 12, 12, 16, 14};
		p.ring(12, 12, 9, W).polyline(hands, 3, W);
		break;
	}
	case Icon::Home: {
		float pts[] = {12, 3, 22, 12, 19, 12, 19, 21, 14.5f, 21, 14.5f, 15, 9.5f, 15, 9.5f, 21, 5, 21, 5, 12, 2, 12};
		p.polygon(pts, 11);
		break;
	}
	case Icon::Image: {
		float hills[] = {4, 18, 9.5f, 11, 13, 15, 15.5f, 12.5f, 20, 18};
		p.frame(2, 4, 20, 16, W).polygon(hills, 5).circle(16, 8.5f, 1.8f);
		break;
	}
	case Icon::Music: {
		float flag[] = {8.5f, 5, 20.5f, 3, 20.5f, 6.5f, 8.5f, 8.5f};
		p.circle(7, 18, 3).circle(17, 16, 3).rect(8.5f, 5, 2, 13).rect(18.5f, 3, 2, 13).polygon(flag, 4);
		break;
	}
	case Icon::Code: {
		float l[] = {8, 6, 2.5f, 12, 8, 18}, r[] = {16, 6, 21.5f, 12, 16, 18};
		p.polyline(l, 3, W).polyline(r, 3, W).stroke(13.5f, 4, 10.5f, 20, W);
		break;
	}
	case Icon::Info:
		p.ring(12, 12, 9, W).circle(12, 7.8f, 1.4f).stroke(12, 10.5f, 12, 17, W);
		break;
	case Icon::Check: {
		float pts[] = {4.5f, 12.5f, 9.5f, 17.5f, 19.5f, 6.5f};
		p.polyline(pts, 3, 2.5f);
		break;
	}
	case Icon::ChevronLeft: {
		float pts[] = {15, 5, 8, 12, 15, 19};
		p.polyline(pts, 3, W);
		break;
	}
	case Icon::ChevronRight: {
		float pts[] = {9, 5, 16, 12, 9, 19};
		p.polyline(pts, 3, W);
		break;
	}
	case Icon::ChevronUp: {
		float pts[] = {5, 15, 12, 8, 19, 15};
		p.polyline(pts, 3, W);
		break;
	}
	case Icon::ChevronDown: {
		float pts[] = {5, 9, 12, 16, 19, 9};
		p.polyline(pts, 3, W);
		break;
	}
	case Icon::Bell:
		p.move(12, 3).cubic(16.5f, 3, 18, 6.5f, 18, 10).line(18, 15).line(20.5f, 18).line(3.5f, 18).line(6, 15).line(6, 10);
		p.cubic(6, 6.5f, 7.5f, 3, 12, 3).close().circle(12, 20.5f, 2);
		break;
	case Icon::Lock:
		p.rect(4, 10, 16, 11).arc(12, 10, 5, W, 0, 180);
		break;
	case Icon::Globe:
		p.ring(12, 12, 9, W).ellipse(12, 12, 4.8f, 9.8f).ellipse(12, 12, 3.2f, 8.2f, true).stroke(3.5f, 12, 20.5f, 12, 1.6f);
		break;
	case Icon::Text:
		p.frame(4, 2, 16, 20, W).stroke(8, 8, 16, 8, 1.6f).stroke(8, 12, 16, 12, 1.6f).stroke(8, 16, 13, 16, 1.6f);
		break;
	case Icon::Monitor:
		p.frame(2, 3, 20, 14, W).rect(11, 17, 2, 3).rect(7, 19.5f, 10, 2);
		break;
	case Icon::Window:
		p.frame(2, 4, 20, 16, W).rect(2, 4, 20, 5);
		break;
	case Icon::Trash: {
		float body[] = {5.5f, 8.5f, 18.5f, 8.5f, 17, 21.5f, 7, 21.5f};
		p.rect(3.5f, 5, 17, 2).rect(9, 2.5f, 6, 2.5f).polygon(body, 4).rect(9, 11, 1.6f, 8, true).rect(13.4f, 11, 1.6f, 8, true);
		break;
	}
	case Icon::Game:
		p.move(7, 6).line(17, 6).cubic(21, 6, 23, 17, 20.5f, 18.5f).cubic(18.5f, 19.5f, 16.5f, 15.5f, 15, 15.5f).line(9, 15.5f);
		p.cubic(7.5f, 15.5f, 5.5f, 19.5f, 3.5f, 18.5f).cubic(1, 17, 3, 6, 7, 6).close();
		p.rect(6, 9.6f, 5, 1.8f, true).rect(7.6f, 8, 1.8f, 5, true).circle(16.5f, 9.5f, 1.3f, true).circle(16.5f, 12.5f, 1.3f, true);
		break;
	case Icon::Play: {
		float pts[] = {7, 4, 20, 12, 7, 20};
		p.polygon(pts, 3);
		break;
	}
	case Icon::Pause:
		p.rect(6, 4, 4, 16).rect(14, 4, 4, 16);
		break;
	case Icon::Previous: {
		float pts[] = {19, 5, 19, 19, 8.5f, 12};
		p.rect(5, 5, 2.5f, 14).polygon(pts, 3);
		break;
	}
	case Icon::Next: {
		float pts[] = {5, 5, 15.5f, 12, 5, 19};
		p.rect(16.5f, 5, 2.5f, 14).polygon(pts, 3);
		break;
	}
	case Icon::Bluetooth: {
		float pts[] = {7, 7.5f, 17, 16.5f, 12, 21, 12, 3, 17, 7.5f, 7, 16.5f};
		p.polyline(pts, 6, W);
		break;
	}
	case Icon::Usb: {
		float head[] = {9, 6.5f, 12, 2, 15, 6.5f}, left[] = {12, 15, 7, 12, 7, 9.5f}, right[] = {12, 13, 17, 10, 17, 8.5f};
		p.stroke(12, 5, 12, 18, W).polygon(head, 3).circle(12, 19.5f, 2.5f).polyline(left, 3, W).rect(5.5f, 6.5f, 3, 3);
		p.polyline(right, 3, W).circle(17, 7, 1.8f);
		break;
	}
	case Icon::File: {
		float outer[] = {5, 2, 14, 2, 19, 7, 19, 22, 5, 22}, inner[] = {7, 4, 7, 20, 17, 20, 17, 9, 12, 9, 12, 4};
		p.polygon(outer, 5).polygon(inner, 6);
		break;
	}
	case Icon::VolumeMute:
	case Icon::VolumeLow: {
		float pts[] = {3, 9, 7, 9, 12, 4.5f, 12, 19.5f, 7, 15, 3, 15};
		p.polygon(pts, 6);
		if (icon == Icon::VolumeLow)
			p.arc(12, 12, 4.5f, W, -50, 50);
		else
			p.stroke(15, 9, 21, 15, W).stroke(21, 9, 15, 15, W);
		break;
	}
	case Icon::Ethernet:
		p.rect(9, 2, 6, 5).rect(11, 7, 2, 4).rect(4, 11, 16, 2).rect(4, 13, 2, 4).rect(18, 13, 2, 4).rect(2, 17, 6, 5).rect(16, 17, 6, 5);
		break;
	default:
		break;
	}
	return p;
}

struct CachedIcon {
	Icon icon;
	int size;
	Mask mask;
};

static Vec<CachedIcon> g_icons;

static Vec<CachedIcon> g_app_dots;

static void draw_app_dots(Canvas &c, int x, int y, int size, Color tint)
{
	for (int i = 0; i < APP_DOT_COUNT; i++) {
		const Mask *mask = nullptr;
		for (const CachedIcon &ci : g_app_dots)
			if (ci.icon == (Icon)i && ci.size == size)
				mask = &ci.mask;
		if (!mask) {
			Path p;
			g_app_dots.push({(Icon)i, size, app_dot(p, i).rasterize(size, size, size / 24.0f)});
			mask = &g_app_dots.back().mask;
		}
		c.draw_mask(*mask, x, y, with_alpha(APP_DOTS[i], tint >> 24));
	}
}

void draw_icon(Canvas &c, Icon icon, Rect area, Color color)
{
	int size = max(min(area.w, area.h), 4);
	if (icon == Icon::Apps) {
		draw_app_dots(c, area.x + (area.w - size) / 2, area.y + (area.h - size) / 2, size, color);
		return;
	}
	const Mask *mask = nullptr;
	for (const CachedIcon &ci : g_icons)
		if (ci.icon == icon && ci.size == size)
			mask = &ci.mask;
	if (!mask) {
		g_icons.push({icon, size, icon_path(icon).rasterize(size, size, size / 24.0f)});
		mask = &g_icons.back().mask;
	}
	c.draw_mask(*mask, area.x + (area.w - size) / 2, area.y + (area.h - size) / 2, color);
}

}
