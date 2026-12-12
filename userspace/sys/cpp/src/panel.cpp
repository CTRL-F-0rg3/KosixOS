#include "sys/panel.hpp"

namespace sys {

static const char *DAYS[] = {"niedziela", "poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota"};
static const char *DAYS_SHORT[] = {"nie", "pon", "wto", "śro", "czw", "pią", "sob"};
static const char *MONTHS[] = {"stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"};
static const char *MONTHS_SHORT[] = {"sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"};

Str clock_text(const struct tm &t, bool seconds)
{
	return seconds ? Str::format("%02d:%02d:%02d", t.tm_hour, t.tm_min, t.tm_sec) : Str::format("%02d:%02d", t.tm_hour, t.tm_min);
}

Str date_text(const struct tm &t)
{
	return Str::format("%s, %d %s %d", DAYS[t.tm_wday % 7], t.tm_mday, MONTHS[t.tm_mon % 12], t.tm_year + 1900);
}

struct tm local_time(int offset)
{
	time_t now = time(nullptr) + (time_t)offset * 60;
	struct tm out;
	gmtime_r(&now, &out);
	return out;
}

Panel::Parts Panel::parts(const PanelStatus &s) const
{
	Parts p;
	Rect bar = rect().inset(4);
	int x = bar.x;
	p.launcher = {x, bar.y, bar.h + 8, bar.h};
	x += p.launcher.w + 4;
	for (int i = 0; i < max(s.workspaces, 1); i++, x += bar.h + 4)
		p.workspaces.push({x, bar.y, bar.h, bar.h});
	int right = bar.right();
	for (int i = (int)tray.size() - 1; i >= 0; i--) {
		int w = bar.h + 6 + (tray[i].label.empty() ? 0 : 52);
		right -= w;
		p.tray.push({right, bar.y, w, bar.h});
		right -= 4;
	}
	for (size_t i = 0, k = p.tray.size(); i < k / 2; i++)
		swap(p.tray[i], p.tray[k - 1 - i]);
	p.clock = {bar.x + (bar.w - 200) / 2, bar.y, 200, bar.h};
	p.title = {x + 8, bar.y, max(p.clock.x - x - 16, 0), bar.h};
	return p;
}

PanelAction Panel::handle(const Input &in, const PanelStatus &s)
{
	PanelAction a;
	if (!in.released || !in.inside || !rect().contains(in.x, in.y))
		return a;
	Parts p = parts(s);
	if (p.launcher.contains(in.x, in.y))
		a.kind = PanelAction::Kind::Launcher, a.anchor = p.launcher;
	for (int i = 0; i < (int)p.workspaces.size(); i++)
		if (p.workspaces[i].contains(in.x, in.y))
			a.kind = PanelAction::Kind::Workspace, a.workspace = i;
	if (p.clock.contains(in.x, in.y))
		a.kind = PanelAction::Kind::Clock, a.anchor = p.clock;
	for (int i = 0; i < (int)p.tray.size(); i++)
		if (p.tray[i].contains(in.x, in.y))
			a.kind = PanelAction::Kind::Tray, a.tray = tray[i].id, a.anchor = p.tray[i];
	return a;
}

void Panel::draw(Canvas &c, const Theme &t, const Input &in, const PanelStatus &s)
{
	Parts parts = this->parts(s);
	Rect bar = rect();
	Ui ui(c, t, in, ui_);
	const Palette &p = t.palette;
	c.clear(bar);
	c.fill_rect(bar, Paint::glass(p.glass));
	c.fill_rect({bar.x, bar.bottom() - 1, bar.w, 1}, p.border);
	ui.icon_button(id("panel.launcher"), parts.launcher, Icon::Apps);
	for (int i = 0; i < (int)parts.workspaces.size(); i++) {
		Rect r = parts.workspaces[i];
		Response res = ui.interact(child(id("panel.workspace"), i), r);
		bool current = i == s.workspace, busy = s.occupied & (1u << i);
		if (res.hovered) {
			ui.hand();
			c.fill_rounded(r, t.metrics.radius_small, p.hover);
		}
		c.fill_rounded(r.centered(current ? 22 : 8, 8), 4, current ? p.accent : busy ? p.text_dim : p.border);
	}
	ui.text(parts.title, s.title.c_str(), t.metrics.font, Weight::Medium, p.text);
	if (s.has_time) {
		Response res = ui.interact(id("panel.clock"), parts.clock);
		if (res.hovered)
			c.fill_rounded(parts.clock, t.metrics.radius_small, p.hover);
		Str text = Str::format("%s %d %s  %s", DAYS_SHORT[s.time.tm_wday % 7], s.time.tm_mday, MONTHS_SHORT[s.time.tm_mon % 12], clock_text(s.time, seconds).c_str());
		ui.text(parts.clock, text.c_str(), t.metrics.font, Weight::Medium, p.text, Align::Center);
	}
	for (int i = 0; i < (int)parts.tray.size(); i++) {
		Rect r = parts.tray[i];
		Response res = ui.interact(child(id("panel.tray"), i), r);
		if (res.hovered) {
			ui.hand();
			c.fill_rounded(r, t.metrics.radius_small, p.hover);
		}
		draw_icon(c, tray[i].icon, Rect{r.x + 3, r.y, r.h, r.h}.centered(r.h * 3 / 5, r.h * 3 / 5), p.text);
		if (!tray[i].label.empty())
			ui.text({r.x + r.h + 2, r.y, r.w - r.h - 4, r.h}, tray[i].label.c_str(), t.metrics.font_small, Weight::Medium, p.text);
	}
	ui.finish();
}

}
