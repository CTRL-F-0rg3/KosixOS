#ifndef SYS_DOCK_HPP
#define SYS_DOCK_HPP

#include "sys/apps.hpp"
#include "sys/ui.hpp"

namespace sys {

enum class Edge { Bottom, Left, Right };

struct DockItem {
	bool has_app = false;
	App app;
	uint64_t owner = 0;
	Str title;
	Vec<uint64_t> windows;
	uint64_t focused = 0;
	bool pinned = false;

	const char *label() const { return has_app ? app.name.c_str() : title.c_str(); }
};

struct DockAction {
	enum class Kind { None, Launch, Focus, Minimize, Close, Menu, Launcher } kind = Kind::None;
	int item = -1;
	uint64_t window = 0;
	Rect anchor;
};

struct DockConfig {
	Edge edge = Edge::Bottom;
	int tile = 48;
	int magnify = 22;
	int margin = 10;
	bool autohide = false;
	bool launcher = true;
};

class Dock {
public:
	DockConfig config;
	Rect screen;

	Dock(Rect screen, DockConfig config = {}) : config(config), screen(screen) { reveal_.to = reveal_.from = config.autohide ? 0 : 1024; }

	void set_pinned(const Vec<App> &apps);
	void sync(const Vec<wire::WindowInfo> &windows, const Launcher &launcher);
	const Vec<DockItem> &items() const { return items_; }

	Rect reserved() const;
	Rect bounds(uint64_t now) const;
	Vec<Rect> tiles(uint64_t now) const;
	bool contains(int x, int y, uint64_t now) const;
	bool animating(uint64_t now) const;
	DockAction handle(const Input &in, uint64_t now);
	void draw(Canvas &c, const Theme &t, uint64_t now);

private:
	int slots() const { return (int)items_.size() + (config.launcher ? 1 : 0); }
	int thickness() const { return config.tile + config.tile / 2; }
	Rect plate(uint64_t now) const;
	Rect backplate(const Vec<Rect> &tiles, uint64_t now) const;
	int scale(int center, uint64_t now) const;

	Vec<App> pinned_;
	Vec<DockItem> items_;
	UiState ui_;
	int hover_ = -1;
	uint64_t hover_since_ = 0;
	bool pointer_ = false;
	int px_ = 0, py_ = 0;
	Tween reveal_, zoom_;
};

}

#endif
