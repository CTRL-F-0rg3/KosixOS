#ifndef SYS_PANEL_HPP
#define SYS_PANEL_HPP

#include <time.h>

#include "sys/ui.hpp"

namespace sys {

struct TrayItem {
	uint64_t id;
	Icon icon;
	Str label;
};

struct PanelStatus {
	int workspace = 0;
	int workspaces = 4;
	uint32_t occupied = 0;
	Str title;
	struct tm time {};
	bool has_time = false;
};

struct PanelAction {
	enum class Kind { None, Launcher, Workspace, Clock, Tray } kind = Kind::None;
	int workspace = -1;
	uint64_t tray = 0;
	Rect anchor;
};

Str clock_text(const struct tm &t, bool seconds = false);
Str date_text(const struct tm &t);
struct tm local_time(int utc_offset_minutes = 60);

class Panel {
public:
	int height;
	Rect screen;
	bool seconds = false;
	Vec<TrayItem> tray;

	Panel(Rect screen, int height = 36) : height(height), screen(screen) {}
	Rect rect() const { return {screen.x, screen.y, screen.w, height}; }
	PanelAction handle(const Input &in, const PanelStatus &s);
	void draw(Canvas &c, const Theme &t, const Input &in, const PanelStatus &s);
	wire::Cursor cursor() const { return ui_.cursor; }

private:
	struct Parts {
		Rect launcher, title, clock;
		Vec<Rect> workspaces, tray;
	};
	Parts parts(const PanelStatus &s) const;
	UiState ui_;
};

}

#endif
