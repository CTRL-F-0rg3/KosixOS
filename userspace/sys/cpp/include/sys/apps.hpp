#ifndef SYS_APPS_HPP
#define SYS_APPS_HPP

#include "sys/icons.hpp"

namespace sys {

struct App {
	Str id;
	Str name;
	Str exec;
	Vec<Str> args;
	Icon icon = Icon::Window;
	Color color = rgb(0x5B5F7A);
	bool pinned = false;

	static bool parse(const char *id, const char *text, App &out);
};

void app_tile(Canvas &c, Rect r, Icon icon, Color color);

class Catalog {
public:
	Vec<App> apps;

	void load(const char *dir = "/usr/share/apps");
	const App *find(const char *id) const;
	Vec<App> pinned() const;
};

class Launcher {
public:
	long launch(const App &app);
	long run(const char *path, const char *const *args);
	const char *app_of(uint64_t pid) const;
	void identify(uint64_t pid, const char *app_id) { remember(pid, app_id); }
	int reap(int &code);

private:
	struct Entry {
		uint64_t pid;
		Str app;
	};
	void remember(uint64_t pid, const char *app_id);
	Vec<Entry> running_;
};

}

#endif
