#ifndef SYS_UI_HPP
#define SYS_UI_HPP

#include "sys/font.hpp"
#include "sys/icons.hpp"
#include "sys/theme.hpp"
#include "sys/wire.hpp"

namespace sys {

using Id = uint64_t;
Id id(const char *label);
Id child(Id parent, int index);

struct Input {
	int x = 0, y = 0;
	bool inside = false;
	bool down = false;
	bool pressed = false;
	bool released = false;
	bool double_click = false;
	int button = 0;
	int scroll = 0;
	Vec<wire::Event> keys;

	bool feed(const wire::Event &e);
	bool active() const { return pressed || released || scroll != 0 || !keys.empty(); }
	void end_frame();
};

struct Tween {
	int from = 0, to = 0;
	uint64_t start = 0, duration = 0;

	int value(uint64_t now) const;
	void set(int target, uint64_t now, uint64_t ms);
	bool running(uint64_t now) const { return now < start + duration && from != to; }
};

struct UiState {
	Id hot = 0, active = 0, focus = 0;
	size_t caret = SIZE_MAX;
	wire::Cursor cursor = wire::Arrow;
};

struct Response {
	bool hovered = false, held = false, pressed = false, clicked = false, double_click = false, secondary = false;
};

enum class TextEdit { None, Changed, Submitted, Cancelled };

class Ui {
public:
	Ui(Canvas &c, const Theme &t, const Input &in, UiState &s) : canvas(c), theme(t), input(in), state_(s) {}
	bool finish();

	Response interact(Id id, Rect r);
	void hand() { cursor_ = wire::Hand; }
	void focus(Id id);

	void panel(Rect r);
	void glass(Rect r, int radius);
	void label(Rect r, const char *s);
	void dim(Rect r, const char *s);
	void heading(Rect r, const char *s);
	void text(Rect r, const char *s, int size, Weight w, Color c, Align a = Align::Left);
	void separator(Rect r);
	bool button(Rect r, const char *label, bool primary = false);
	Response icon_button(Id id, Rect r, Icon icon);
	bool toggle(Id id, Rect r, bool &value);
	bool switch_row(Rect r, const char *label, bool &value);
	bool checkbox(Rect r, const char *label, bool &value);
	bool slider(Id id, Rect r, int &value, int lo, int hi);
	void progress(Rect r, int value, int max_value);
	TextEdit text_field(Id id, Rect r, Str &value, const char *placeholder);
	int list(Id id, Rect r, const Str *items, int count, int &selected, int &scroll);
	void bubble(int x, int y, const char *s);
	void tooltip(Rect anchor, const char *s, bool above = true);
	void bubble_size(const char *s, int &w, int &h) const;

	Canvas &canvas;
	const Theme &theme;
	const Input &input;

private:
	UiState &state_;
	Id hot_ = 0;
	wire::Cursor cursor_ = wire::Arrow;
};

struct MenuItem {
	Str label;
	Str hint;
	bool enabled = true;
	bool separator = false;
	int checked = -1;
};

class Menu {
public:
	Vec<MenuItem> items;
	Rect rect;

	void open(Rect anchor, Rect screen, int font);
	int handle(const Input &in, bool &dismissed);
	void draw(Ui &ui) const;

private:
	int hover_ = -1;
	Rect row(int i) const;
};

}

#endif
