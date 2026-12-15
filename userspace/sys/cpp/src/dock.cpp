#include <math.h>

#include "sys/dock.hpp"

namespace sys {

static constexpr uint64_t ANIM_MS = 160;
static constexpr uint64_t HOVER_DELAY_MS = 400;

void Dock::set_pinned(const Vec<App> &apps)
{
	pinned_ = apps;
	sync({}, Launcher());
}

void Dock::sync(const Vec<wire::WindowInfo> &windows, const Launcher &launcher)
{
	Vec<DockItem> items;
	for (const App &a : pinned_) {
		DockItem it;
		it.has_app = true, it.app = a, it.title = a.name, it.pinned = true;
		items.push(static_cast<DockItem &&>(it));
	}
	size_t pinned = items.size();
	for (const wire::WindowInfo &w : windows) {
		const char *app_id = launcher.app_of(w.owner);
		int slot = -1;
		for (size_t i = 0; i < items.size() && slot < 0; i++) {
			if (app_id && items[i].has_app && items[i].app.id == app_id)
				slot = (int)i;
			else if (!app_id && i >= pinned && items[i].owner == w.owner)
				slot = (int)i;
		}
		if (slot < 0) {
			DockItem it;
			it.owner = w.owner, it.title = w.title;
			for (const DockItem &old : items_)
				if (app_id && old.has_app && old.app.id == app_id)
					it.has_app = true, it.app = old.app;
			items.push(static_cast<DockItem &&>(it));
			slot = (int)items.size() - 1;
		}
		DockItem &it = items[slot];
		it.windows.push(w.id);
		if (w.focused)
			it.focused = w.id;
		if (!it.has_app || it.title.empty())
			it.title = w.title;
	}
	items_ = static_cast<Vec<DockItem> &&>(items);
	if (hover_ >= slots())
		hover_ = -1;
}

Rect Dock::reserved() const
{
	if (config.autohide)
		return {};
	int t = thickness() + config.margin;
	switch (config.edge) {
	case Edge::Left:
		return {screen.x, screen.y, t, screen.h};
	case Edge::Right:
		return {screen.right() - t, screen.y, t, screen.h};
	default:
		return {screen.x, screen.bottom() - t, screen.w, t};
	}
}

Rect Dock::plate(uint64_t now) const
{
	int gap = config.tile / 4;
	int len = slots() * (config.tile + gap) + gap, thick = thickness(), m = config.margin;
	int hidden = thick + m + 4;
	int off = hidden - hidden * reveal_.value(now) / 1024;
	switch (config.edge) {
	case Edge::Left:
		return {screen.x + m - off, screen.y + (screen.h - len) / 2, thick, len};
	case Edge::Right:
		return {screen.right() - m - thick + off, screen.y + (screen.h - len) / 2, thick, len};
	default:
		return {screen.x + (screen.w - len) / 2, screen.bottom() - m - thick + off, len, thick};
	}
}

int Dock::scale(int center, uint64_t now) const
{
	if (!pointer_)
		return 0;
	int along = config.edge == Edge::Bottom ? px_ : py_;
	float d = (along - center) / (config.tile * 2.6f);
	if (fabsf(d) >= 1)
		return 0;
	return (int)((cosf(d * 3.14159265f) + 1) / 2 * config.magnify * zoom_.value(now) / 1024);
}

Vec<Rect> Dock::tiles(uint64_t now) const
{
	Rect p = plate(now);
	int tile = config.tile, gap = tile / 4;
	bool vertical = config.edge != Edge::Bottom;
	int base = (vertical ? p.y : p.x) + gap;
	Vec<int> sizes;
	int total = 0;
	for (int i = 0; i < slots(); i++) {
		sizes.push(tile + scale(base + i * (tile + gap) + tile / 2, now));
		total += sizes.back() + (i ? gap : 0);
	}
	int at = (vertical ? p.y + p.h / 2 : p.x + p.w / 2) - total / 2;
	Vec<Rect> out;
	for (int s : sizes) {
		switch (config.edge) {
		case Edge::Left:
			out.push({p.x + tile / 4, at, s, s});
			break;
		case Edge::Right:
			out.push({p.right() - tile / 4 - s, at, s, s});
			break;
		default:
			out.push({at, p.bottom() - tile / 4 - s, s, s});
		}
		at += s + gap;
	}
	return out;
}

Rect Dock::backplate(const Vec<Rect> &t, uint64_t now) const
{
	Rect p = plate(now);
	if (t.empty())
		return p;
	int gap = config.tile / 4;
	if (config.edge == Edge::Bottom)
		return {t[0].x - gap, p.y, t.back().right() + gap - (t[0].x - gap), p.h};
	return {p.x, t[0].y - gap, p.w, t.back().bottom() + gap - (t[0].y - gap)};
}

Rect Dock::bounds(uint64_t now) const
{
	Rect p = plate(now);
	int grow = config.magnify * 2 + config.tile, extra = config.magnify + config.tile / 2 + 48;
	switch (config.edge) {
	case Edge::Left:
		return {p.x, p.y - grow, p.w + extra + 160, p.h + grow * 2};
	case Edge::Right:
		return {p.x - extra - 160, p.y - grow, p.w + extra + 160, p.h + grow * 2};
	default:
		return {p.x - grow, p.y - extra, p.w + grow * 2, p.h + extra};
	}
}

bool Dock::contains(int x, int y, uint64_t now) const
{
	Vec<Rect> t = tiles(now);
	if (backplate(t, now).outset(4).contains(x, y))
		return true;
	for (const Rect &r : t)
		if (r.contains(x, y))
			return true;
	return false;
}

bool Dock::animating(uint64_t now) const
{
	return reveal_.running(now) || zoom_.running(now) || (hover_ >= 0 && now < hover_since_ + HOVER_DELAY_MS + 20);
}

DockAction Dock::handle(const Input &in, uint64_t now)
{
	DockAction a;
	bool over = in.inside && contains(in.x, in.y, now);
	pointer_ = over, px_ = in.x, py_ = in.y;
	zoom_.set(over ? 1024 : 0, now, ANIM_MS);
	if (config.autohide) {
		Rect trigger = config.edge == Edge::Bottom ? Rect{screen.x, screen.bottom() - 2, screen.w, 2}
			       : config.edge == Edge::Left ? Rect{screen.x, screen.y, 2, screen.h}
							   : Rect{screen.right() - 2, screen.y, 2, screen.h};
		reveal_.set(over || (in.inside && trigger.contains(in.x, in.y)) ? 1024 : 0, now, ANIM_MS * 2);
	}
	Vec<Rect> t = tiles(now);
	int hover = -1;
	for (int i = 0; over && i < (int)t.size(); i++)
		if (t[i].contains(in.x, in.y))
			hover = i;
	if (hover != hover_)
		hover_ = hover, hover_since_ = now;
	if (hover < 0)
		return a;
	if (hover == (int)items_.size()) {
		if (in.released)
			a.kind = DockAction::Kind::Launcher;
		return a;
	}
	const DockItem &it = items_[hover];
	a.item = hover;
	a.anchor = t[hover];
	if (in.pressed && in.button == 1) {
		a.kind = DockAction::Kind::Menu;
		return a;
	}
	if (!in.released || in.button == 1)
		return a;
	if (in.button == 2) {
		if (!it.windows.empty())
			a.kind = DockAction::Kind::Close, a.window = it.windows[0];
		return a;
	}
	if (it.windows.empty()) {
		if (it.has_app)
			a.kind = DockAction::Kind::Launch;
		return a;
	}
	int focused = -1;
	for (int i = 0; i < (int)it.windows.size(); i++)
		if (it.windows[i] == it.focused)
			focused = i;
	if (focused >= 0 && it.windows.size() == 1)
		a.kind = DockAction::Kind::Minimize, a.window = it.windows[0];
	else
		a.kind = DockAction::Kind::Focus, a.window = it.windows[focused >= 0 ? (focused + 1) % it.windows.size() : 0];
	return a;
}

void Dock::draw(Canvas &c, const Theme &theme, uint64_t now)
{
	Vec<Rect> t = tiles(now);
	Rect plate = backplate(t, now);
	Input none;
	Ui ui(c, theme, none, ui_);
	const Palette &p = theme.palette;
	ui.glass(plate, theme.metrics.radius + 4);
	for (int i = 0; i < (int)items_.size(); i++) {
		const DockItem &it = items_[i];
		Rect r = t[i];
		app_tile(c, r, it.has_app ? it.app.icon : Icon::Window, it.has_app ? it.app.color : p.accent);
		int dots = min((int)it.windows.size(), 3);
		for (int d = 0; d < dots; d++) {
			int off = (d * 2 - dots + 1) * 5;
			int dx = config.edge == Edge::Bottom ? r.x + r.w / 2 + off : config.edge == Edge::Left ? plate.x + 5 : plate.right() - 5;
			int dy = config.edge == Edge::Bottom ? plate.bottom() - 5 : r.y + r.h / 2 + off;
			c.fill_circle(dx, dy, 2, it.focused ? lighten(p.accent, 60) : p.text_dim);
		}
	}
	if (config.launcher) {
		Rect r = t.back();
		c.fill_rounded(r, r.w * 23 / 100, p.hover);
		c.stroke_rounded(r, r.w * 23 / 100, 1, p.border);
		draw_icon(c, Icon::Apps, r.centered(r.w / 2, r.w / 2), p.text);
	}
	if (hover_ >= 0 && now >= hover_since_ + HOVER_DELAY_MS) {
		const char *label = hover_ == (int)items_.size() ? "Aplikacje" : items_[hover_].label();
		Rect anchor = t[hover_];
		int w, h;
		ui.bubble_size(label, w, h);
		if (config.edge == Edge::Bottom)
			ui.tooltip(anchor, label, true);
		else if (config.edge == Edge::Left)
			ui.bubble(anchor.right() + 12, anchor.y + (anchor.h - h) / 2, label);
		else
			ui.bubble(anchor.x - 12 - w, anchor.y + (anchor.h - h) / 2, label);
	}
	ui.finish();
}

}
