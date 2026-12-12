#include "sys/ui.hpp"

namespace sys {

enum : uint16_t { KEY_ENTER = 0x28, KEY_ESCAPE = 0x29, KEY_BACKSPACE = 0x2A, KEY_DELETE = 0x4C, KEY_RIGHT = 0x4F, KEY_LEFT = 0x50, KEY_DOWN = 0x51, KEY_UP = 0x52, KEY_HOME = 0x4A, KEY_END = 0x4D };

Id id(const char *s)
{
	uint64_t h = 0xCBF29CE484222325ull;
	while (*s)
		h = (h ^ (uint8_t)*s++) * 0x100000001B3ull;
	return h;
}

Id child(Id parent, int index) { return (parent ^ (uint64_t)index) * 0x100000001B3ull; }

bool Input::feed(const wire::Event &e)
{
	using T = wire::EventType;
	switch (e.type) {
	case T::PointerMove:
		x = e.x, y = e.y, inside = true;
		down = down && e.held;
		return true;
	case T::PointerDown:
		x = e.x, y = e.y, inside = true, down = true, pressed = true, double_click = e.double_click, button = e.button;
		return true;
	case T::PointerUp:
		x = e.x, y = e.y, down = false, released = true;
		return true;
	case T::Scroll:
		x = e.x, y = e.y, inside = true, scroll += e.scroll;
		return true;
	case T::Leave:
		inside = false;
		if (down)
			down = false, released = true;
		return true;
	case T::Key:
		if (e.pressed)
			keys.push(e);
		return true;
	default:
		return false;
	}
}

void Input::end_frame()
{
	pressed = released = double_click = false;
	scroll = 0;
	keys.clear();
}

int Tween::value(uint64_t now) const
{
	if (duration == 0 || now >= start + duration)
		return to;
	float t = (float)(now - start) / duration;
	float e = 1 - (1 - t) * (1 - t) * (1 - t);
	return from + (int)((to - from) * e);
}

void Tween::set(int target, uint64_t now, uint64_t ms)
{
	if (target == to)
		return;
	from = value(now);
	to = target;
	start = now;
	duration = ms;
}

void Ui::focus(Id id)
{
	if (state_.focus == 0) {
		state_.focus = id;
		state_.caret = SIZE_MAX;
	}
}

bool Ui::finish()
{
	bool changed = state_.hot != hot_;
	state_.hot = hot_;
	if (input.released)
		state_.active = 0;
	if (input.pressed && hot_ == 0)
		state_.focus = 0;
	state_.cursor = cursor_;
	return changed;
}

Response Ui::interact(Id id, Rect r)
{
	Response out;
	bool over = input.inside && r.contains(input.x, input.y);
	out.hovered = over && (state_.active == 0 || state_.active == id);
	if (out.hovered)
		hot_ = id;
	if (out.hovered && input.pressed) {
		if (input.button == 1) {
			out.secondary = true;
		} else {
			state_.active = id;
			out.pressed = true;
			out.double_click = input.double_click;
		}
	}
	if (state_.active == id) {
		out.held = input.down;
		if (input.released)
			out.clicked = over;
	}
	return out;
}

void Ui::panel(Rect r)
{
	if (theme.shadows)
		canvas.shadow(r, theme.metrics.radius, 18, theme.palette.shadow, 0, 6);
	canvas.fill_rounded(r, theme.metrics.radius, theme.palette.surface);
	canvas.stroke_rounded(r, theme.metrics.radius, 1, theme.palette.border);
}

void Ui::glass(Rect r, int radius)
{
	if (theme.shadows)
		canvas.shadow(r, radius, 20, theme.palette.shadow, 0, 8);
	canvas.fill_rounded(r, radius, Paint::glass(theme.palette.glass));
	canvas.stroke_rounded(r, radius, 1, theme.palette.border);
}

void Ui::text(Rect r, const char *s, int size, Weight w, Color c, Align a) { draw_text_in(canvas, r, s, size, c, w, a); }
void Ui::label(Rect r, const char *s) { text(r, s, theme.metrics.font, Weight::Regular, theme.palette.text); }
void Ui::dim(Rect r, const char *s) { text(r, s, theme.metrics.font_small, Weight::Regular, theme.palette.text_dim); }
void Ui::heading(Rect r, const char *s) { text(r, s, theme.metrics.font_title, Weight::Bold, theme.palette.text); }
void Ui::separator(Rect r) { canvas.fill_rect({r.x, r.y + r.h / 2, r.w, 1}, theme.palette.border); }

bool Ui::button(Rect r, const char *label, bool primary)
{
	Response res = interact(id(label), r);
	if (res.hovered)
		hand();
	const Palette &p = theme.palette;
	Color base = primary ? p.accent : p.surface_alt;
	Color face = res.held ? darken(base, 40) : res.hovered ? lighten(base, 22) : base;
	canvas.fill_rounded(r, theme.metrics.radius_small, face);
	if (!primary)
		canvas.stroke_rounded(r, theme.metrics.radius_small, 1, p.border);
	text(r.inset(6), label, theme.metrics.font, Weight::Medium, primary ? p.on_accent : p.text, Align::Center);
	return res.clicked;
}

Response Ui::icon_button(Id id, Rect r, Icon icon)
{
	Response res = interact(id, r);
	if (res.held || res.hovered)
		canvas.fill_rounded(r, theme.metrics.radius_small, res.held ? theme.palette.pressed : theme.palette.hover);
	if (res.hovered)
		hand();
	int s = min(r.w, r.h) * 3 / 5;
	draw_icon(canvas, icon, r.centered(s, s), theme.palette.text);
	return res;
}

bool Ui::toggle(Id id, Rect r, bool &value)
{
	Response res = interact(id, r);
	if (res.hovered)
		hand();
	if (res.clicked)
		value = !value;
	Rect track{r.right() - 40, r.y + (r.h - 22) / 2, 40, 22};
	canvas.fill_rounded(track, 11, value ? theme.palette.accent : theme.palette.pressed);
	canvas.fill_circle(value ? track.right() - 11 : track.x + 11, track.y + 11, 8, res.hovered ? rgb(0xFFFFFF) : rgb(0xE8E8EE));
	return res.clicked;
}

bool Ui::switch_row(Rect r, const char *label, bool &value)
{
	this->label({r.x, r.y, r.w - 48, r.h}, label);
	return toggle(id(label), r, value);
}

bool Ui::checkbox(Rect r, const char *label, bool &value)
{
	Response res = interact(id(label), r);
	if (res.hovered)
		hand();
	if (res.clicked)
		value = !value;
	Rect box{r.x, r.y + (r.h - 18) / 2, 18, 18};
	if (value) {
		canvas.fill_rounded(box, 5, theme.palette.accent);
		draw_icon(canvas, Icon::Check, box.inset(2), theme.palette.on_accent);
	} else {
		canvas.stroke_rounded(box, 5, 2, res.hovered ? theme.palette.accent : theme.palette.border);
	}
	this->label({box.right() + 8, r.y, r.w - 26, r.h}, label);
	return res.clicked;
}

bool Ui::slider(Id id, Rect r, int &value, int lo, int hi)
{
	Response res = interact(id, r);
	int span = max(hi - lo, 1), before = value;
	if (res.held || res.pressed)
		value = lo + clamp(input.x - r.x, 0, r.w) * span / max(r.w, 1);
	if (res.hovered && input.scroll)
		value = clamp(value - (input.scroll > 0 ? 1 : -1) * max(span / 20, 1), lo, hi);
	if (res.hovered)
		hand();
	int cy = r.y + r.h / 2, x = r.x + (value - lo) * r.w / span;
	canvas.fill_rounded({r.x, cy - 3, r.w, 6}, 3, theme.palette.pressed);
	canvas.fill_rounded({r.x, cy - 3, x - r.x, 6}, 3, theme.palette.accent);
	canvas.fill_circle(x, cy, res.hovered || res.held ? 9 : 8, rgb(0xFFFFFF));
	return value != before;
}

void Ui::progress(Rect r, int value, int max_value)
{
	max_value = max(max_value, 1);
	canvas.fill_rounded(r, r.h / 2, theme.palette.pressed);
	int w = r.w * clamp(value, 0, max_value) / max_value;
	if (w > 0)
		canvas.fill_rounded({r.x, r.y, max(w, r.h), r.h}, r.h / 2, theme.palette.accent);
}

static size_t prev_char(const Str &s, size_t i)
{
	while (i > 0 && (s.c_str()[--i] & 0xC0) == 0x80)
		;
	return i;
}

static size_t next_char(const Str &s, size_t i)
{
	if (i >= s.size())
		return i;
	i++;
	while (i < s.size() && (s.c_str()[i] & 0xC0) == 0x80)
		i++;
	return i;
}

static void utf8(uint32_t cp, char *out)
{
	if (cp < 0x80)
		out[0] = (char)cp, out[1] = 0;
	else if (cp < 0x800)
		out[0] = (char)(0xC0 | cp >> 6), out[1] = (char)(0x80 | (cp & 63)), out[2] = 0;
	else
		out[0] = (char)(0xE0 | cp >> 12), out[1] = (char)(0x80 | ((cp >> 6) & 63)), out[2] = (char)(0x80 | (cp & 63)), out[3] = 0;
}

TextEdit Ui::text_field(Id id, Rect r, Str &value, const char *placeholder)
{
	Response res = interact(id, r);
	if (res.pressed) {
		state_.focus = id;
		state_.caret = SIZE_MAX;
	}
	if (res.hovered)
		cursor_ = wire::TextCursor;
	bool focused = state_.focus == id;
	TextEdit result = TextEdit::None;
	if (focused) {
		state_.caret = min(state_.caret, value.size());
		for (const wire::Event &k : input.keys) {
			size_t c = state_.caret;
			switch (k.key) {
			case KEY_ENTER:
				result = TextEdit::Submitted;
				break;
			case KEY_ESCAPE:
				result = TextEdit::Cancelled;
				state_.focus = 0;
				break;
			case KEY_BACKSPACE:
				if (c > 0) {
					size_t p = prev_char(value, c);
					Str tail(value.c_str() + c);
					value.truncate(p);
					value.append(tail);
					state_.caret = p;
					result = TextEdit::Changed;
				}
				break;
			case KEY_DELETE:
				if (c < value.size()) {
					Str tail(value.c_str() + next_char(value, c));
					value.truncate(c);
					value.append(tail);
					result = TextEdit::Changed;
				}
				break;
			case KEY_LEFT:
				state_.caret = prev_char(value, c);
				break;
			case KEY_RIGHT:
				state_.caret = next_char(value, c);
				break;
			case KEY_HOME:
				state_.caret = 0;
				break;
			case KEY_END:
				state_.caret = value.size();
				break;
			default:
				if (k.text >= 32 && k.text != 127) {
					char buf[5];
					utf8(k.text, buf);
					Str tail(value.c_str() + c);
					value.truncate(c);
					value.append(buf).append(tail);
					state_.caret = c + strlen(buf);
					result = TextEdit::Changed;
				}
			}
		}
	}
	const Palette &p = theme.palette;
	int radius = theme.metrics.radius_small;
	canvas.fill_rounded(r, radius, p.surface_alt);
	canvas.stroke_rounded(r, radius, focused ? 2 : 1, focused ? p.accent : p.border);
	Rect inner = r.inset(10);
	int size = theme.metrics.font;
	if (value.empty() && !focused) {
		text(inner, placeholder, size, Weight::Regular, p.text_dim);
	} else {
		Str before(value.c_str(), min(state_.caret, value.size()));
		int caret_px = text_width(before.c_str(), size);
		int shift = max(caret_px - inner.w + 2, 0);
		int h = text_height(size);
		int y = r.y + (r.h - h) / 2;
		Rect old = canvas.set_clip(inner.intersect(canvas.clip()));
		draw_text(canvas, inner.x - shift, y, value.c_str(), size, p.text);
		if (focused)
			canvas.fill_rect({inner.x - shift + caret_px, y, 2, h}, p.accent);
		canvas.set_clip(old);
	}
	return result;
}

int Ui::list(Id id, Rect r, const Str *items, int count, int &selected, int &scroll)
{
	int row_h = theme.metrics.control_height;
	int max_scroll = max(count * row_h - r.h, 0);
	if (input.inside && r.contains(input.x, input.y) && input.scroll)
		scroll = clamp(scroll + input.scroll * row_h, 0, max_scroll);
	int activated = -1;
	if (state_.focus == id) {
		for (const wire::Event &k : input.keys) {
			if (k.key == KEY_DOWN)
				selected = min(selected + 1, count - 1);
			else if (k.key == KEY_UP)
				selected = max(selected - 1, 0);
			else if (k.key == KEY_ENTER)
				activated = selected;
		}
		scroll = clamp(scroll, max(selected * row_h + row_h - r.h, 0), min(selected * row_h, max_scroll));
	}
	Rect old = canvas.set_clip(r.intersect(canvas.clip()));
	for (int i = max(scroll / row_h, 0); i < count; i++) {
		Rect row{r.x, r.y + i * row_h - scroll, r.w, row_h};
		if (row.y >= r.bottom())
			break;
		Response res = interact(child(id, i), row.intersect(r));
		if (res.pressed) {
			selected = i;
			state_.focus = id;
			if (res.double_click)
				activated = i;
		}
		if (i == selected)
			canvas.fill_rounded(row.inset(2), theme.metrics.radius_small, with_alpha(theme.palette.accent, 0x50));
		else if (res.hovered)
			canvas.fill_rounded(row.inset(2), theme.metrics.radius_small, theme.palette.hover);
		text({row.x + 12, row.y, row.w - 24, row.h}, items[i].c_str(), theme.metrics.font, Weight::Regular, theme.palette.text);
	}
	canvas.set_clip(old);
	return activated;
}

void Ui::bubble_size(const char *s, int &w, int &h) const
{
	w = text_width(s, theme.metrics.font_small, Weight::Medium) + 20;
	h = text_height(theme.metrics.font_small, Weight::Medium) + 12;
}

void Ui::bubble(int x, int y, const char *s)
{
	int w, h;
	bubble_size(s, w, h);
	Rect r{x, y, w, h};
	glass(r, h / 2);
	text(r, s, theme.metrics.font_small, Weight::Medium, theme.palette.text, Align::Center);
}

void Ui::tooltip(Rect anchor, const char *s, bool above)
{
	int w, h;
	bubble_size(s, w, h);
	Rect b = canvas.bounds();
	int x = clamp(anchor.x + (anchor.w - w) / 2, b.x + 4, max(b.right() - w - 4, b.x + 4));
	bubble(x, above ? anchor.y - h - 8 : anchor.bottom() + 8, s);
}

static constexpr int MENU_ROW = 30, MENU_SEPARATOR = 9, MENU_PAD = 6;

void Menu::open(Rect anchor, Rect screen, int font)
{
	int w = 180, h = MENU_PAD * 2;
	for (const MenuItem &i : items) {
		w = max(w, text_width(i.label.c_str(), font) + text_width(i.hint.c_str(), font) + 72);
		h += i.separator ? MENU_SEPARATOR : MENU_ROW;
	}
	int x = anchor.x, y = anchor.bottom() + 6;
	if (y + h > screen.bottom())
		y = anchor.y - h - 6;
	if (x + w > screen.right())
		x = screen.right() - w - 6;
	rect = {max(x, screen.x + 6), max(y, screen.y + 6), w, h};
	hover_ = -1;
}

Rect Menu::row(int index) const
{
	int y = rect.y + MENU_PAD;
	for (int i = 0; i < index; i++)
		y += items[i].separator ? MENU_SEPARATOR : MENU_ROW;
	return {rect.x + MENU_PAD, y, rect.w - MENU_PAD * 2, items[index].separator ? MENU_SEPARATOR : MENU_ROW};
}

int Menu::handle(const Input &in, bool &dismissed)
{
	bool over = in.inside && rect.contains(in.x, in.y);
	hover_ = -1;
	for (int i = 0; over && i < (int)items.size(); i++)
		if (!items[i].separator && row(i).contains(in.x, in.y))
			hover_ = i;
	for (const wire::Event &k : in.keys)
		if (k.key == KEY_ESCAPE)
			dismissed = true;
	if (in.pressed && !over)
		dismissed = true;
	if (in.released && over && hover_ >= 0 && items[hover_].enabled)
		return hover_;
	return -1;
}

void Menu::draw(Ui &ui) const
{
	const Theme &t = ui.theme;
	ui.glass(rect, t.metrics.radius_small + 2);
	for (int i = 0; i < (int)items.size(); i++) {
		const MenuItem &item = items[i];
		Rect r = row(i);
		if (item.separator) {
			ui.canvas.fill_rect({r.x + 8, r.y + r.h / 2, r.w - 16, 1}, t.palette.border);
			continue;
		}
		if (i == hover_ && item.enabled)
			ui.canvas.fill_rounded(r, t.metrics.radius_small, with_alpha(t.palette.accent, 0x60));
		if (item.checked == 1)
			draw_icon(ui.canvas, Icon::Check, {r.x + 6, r.y + 7, 16, 16}, lighten(t.palette.accent, 40));
		Rect label{r.x + 28, r.y, r.w - 36, r.h};
		ui.text(label, item.label.c_str(), t.metrics.font, Weight::Regular, item.enabled ? t.palette.text : t.palette.text_dim);
		if (!item.hint.empty())
			ui.text(label, item.hint.c_str(), t.metrics.font, Weight::Regular, t.palette.text_dim, Align::Right);
	}
}

}
