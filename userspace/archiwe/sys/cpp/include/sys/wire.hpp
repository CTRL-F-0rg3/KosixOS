#ifndef SYS_WIRE_HPP
#define SYS_WIRE_HPP

#include "kosix/ipc.h"
#include "sys/base.hpp"
#include "sys/canvas.hpp"

namespace sys::wire {

enum Role : uint64_t { Toplevel = 0, Background = 1, Overlay = 2 };
enum Cursor : uint64_t { Arrow = 0, Hand = 1, TextCursor = 2 };
enum Mod : uint8_t { Shift = 1, Ctrl = 2, Alt = 4, Logo = 8, AltGr = 16, Caps = 32 };
enum Wm : uint64_t { WmClose = 1, WmMinimize, WmRestore, WmFocus, WmMaximize, WmFloat, WmOrient, WmWorkspace, WmSend, WmTiling };

enum class EventType { None, Configure, PointerMove, PointerDown, PointerUp, Scroll, Leave, Key, Close, State, Bind, Super, Windows };

struct Event {
	EventType type = EventType::None;
	uint64_t surface = 0;
	int x = 0, y = 0;
	int width = 0, height = 0;
	uint64_t flags = 0;
	int button = 0;
	bool double_click = false;
	bool held = false;
	int scroll = 0;
	uint16_t key = 0;
	bool pressed = false;
	bool repeat = false;
	uint32_t text = 0;
	uint8_t mods = 0;
	uint64_t bind = 0;
};

struct State {
	uint64_t focused = 0;
	int workspace = 0;
	uint32_t occupied = 0;
	bool tiling = false;
	int windows = 0;
};

struct WindowInfo {
	uint64_t id = 0;
	uint64_t owner = 0;
	int workspace = 0;
	bool focused = false;
	bool minimized = false;
	bool maximized = false;
	Str title;
};

struct Decor {
	Color glass, surface, border, text, text_dim, shadow, close, minimize, maximize, accent, idle;
	uint8_t radius, blur, flags;
};

class Surface {
public:
	uint64_t id = 0;
	int width = 0;
	int height = 0;
	int stride = 0;
	kx_shm shm{};

	uint32_t *pixels() { return static_cast<uint32_t *>(shm.addr); }
	Canvas canvas(bool layer = false) { return Canvas(pixels(), width, height, stride, layer); }
};

class Connection {
public:
	bool connect(bool shell = false);
	int screen_width() const { return width_; }
	int screen_height() const { return height_; }
	const State &state() const { return state_; }

	bool create(Surface &s, Role role, int w, int h, int min_w = 64, int min_h = 64);
	void commit(Surface &s, Rect r);
	void commit(Surface &s) { commit(s, {0, 0, s.width, s.height}); }
	void title(Surface &s, const char *t);
	void destroy(Surface &s);
	void grab(Surface &s, int level);
	void cursor(Surface &s, Cursor c);
	void decor(const Decor &d);
	void area(Rect r, int gap);
	void bind(uint64_t index, uint8_t mods, uint16_t usage);
	void wm(Wm op, uint64_t window = 0, uint64_t arg = 0);
	Str title_of(uint64_t window);
	Vec<WindowInfo> windows();
	bool next(Event &e, uint64_t timeout_ms);

private:
	bool request(uint64_t label, const uint64_t *regs, int n, kx_msg *reply = nullptr);

	kx_endpoint server_ = 0;
	kx_endpoint events_ = 0;
	int width_ = 0;
	int height_ = 0;
	State state_{};
};

}

#endif
