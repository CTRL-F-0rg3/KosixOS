#include <dirent.h>
#include <spawn.h>
#include <sys/wait.h>

#include "sys/apps.hpp"

extern char **environ;

namespace sys {

bool App::parse(const char *id, const char *text, App &out)
{
	out = App{};
	out.id = Str(id);
	out.name = Str(id);
	for (const KeyValue &e : parse_config(text)) {
		if (e.key == "name")
			out.name = e.value;
		else if (e.key == "exec")
			out.exec = e.value;
		else if (e.key == "icon")
			out.icon = icon_by_name(e.value.c_str(), out.icon);
		else if (e.key == "color")
			out.color = parse_color(e.value.c_str(), out.color);
		else if (e.key == "pinned")
			out.pinned = e.value == "true" || e.value == "yes" || e.value == "tak" || e.value == "1";
		else if (e.key == "args") {
			const char *p = e.value.c_str();
			while (*p) {
				while (*p == ' ')
					p++;
				const char *start = p;
				while (*p && *p != ' ')
					p++;
				if (p > start)
					out.args.push(Str(start, (size_t)(p - start)));
			}
		}
	}
	return !out.exec.empty();
}

void app_tile(Canvas &c, Rect r, Icon icon, Color color)
{
	int radius = r.w * 23 / 100;
	c.fill_rounded(r, radius, Paint::vertical(lighten(color, 40), darken(color, 30)));
	c.stroke_rounded(r, radius, 1, rgba(255, 255, 255, 0x40));
	int s = r.w * 56 / 100;
	draw_icon(c, icon, r.centered(s, s), rgb(0xFFFFFF));
}

void Catalog::load(const char *dir)
{
	apps.clear();
	DIR *d = opendir(dir);
	if (!d)
		return;
	while (struct dirent *e = readdir(d)) {
		size_t len = strlen(e->d_name);
		if (len < 5 || strcmp(e->d_name + len - 4, ".app") != 0)
			continue;
		Str id(e->d_name, len - 4);
		Str path = Str::format("%s/%s", dir, e->d_name);
		App app;
		if (App::parse(id.c_str(), read_file(path.c_str()).c_str(), app))
			apps.push(static_cast<App &&>(app));
	}
	closedir(d);
	for (size_t i = 1; i < apps.size(); i++)
		for (size_t k = i; k > 0 && strcmp(apps[k - 1].name.c_str(), apps[k].name.c_str()) > 0; k--)
			swap(apps[k - 1], apps[k]);
}

const App *Catalog::find(const char *id) const
{
	for (const App &a : apps)
		if (a.id == id)
			return &a;
	return nullptr;
}

Vec<App> Catalog::pinned() const
{
	Vec<App> out;
	for (const App &a : apps)
		if (a.pinned)
			out.push(a);
	return out;
}

long Launcher::run(const char *path, const char *const *args)
{
	pid_t pid;
	if (posix_spawn(&pid, path, nullptr, nullptr, const_cast<char *const *>(args), environ) != 0)
		return -1;
	return pid;
}

long Launcher::launch(const App &app)
{
	Vec<const char *> argv;
	argv.push(app.exec.c_str());
	for (const Str &a : app.args)
		argv.push(a.c_str());
	argv.push(nullptr);
	long pid = run(app.exec.c_str(), argv.data());
	if (pid > 0)
		remember((uint64_t)pid, app.id.c_str());
	return pid;
}

void Launcher::remember(uint64_t pid, const char *app_id)
{
	for (Entry &e : running_)
		if (e.pid == pid) {
			e.app = Str(app_id);
			return;
		}
	running_.push({pid, Str(app_id)});
}

const char *Launcher::app_of(uint64_t pid) const
{
	for (const Entry &e : running_)
		if (e.pid == pid)
			return e.app.c_str();
	return nullptr;
}

int Launcher::reap(int &code)
{
	int status;
	pid_t pid = waitpid(-1, &status, WNOHANG);
	if (pid <= 0)
		return 0;
	code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
	for (size_t i = 0; i < running_.size(); i++)
		if (running_[i].pid == (uint64_t)pid)
			running_.remove(i);
	return pid;
}

}
