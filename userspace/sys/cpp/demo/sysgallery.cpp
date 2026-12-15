#include <stdio.h>

#include "sys/sys.hpp"

using namespace sys;

namespace {

constexpr int SIDEBAR = 200;
constexpr int THUMB_W = 220;
constexpr int THUMB_H = 138;

enum class Page { Widgets, Icons, Wallpapers, Dock, Count };

const char *PAGE_NAMES[] = {"Widżety", "Ikony", "Tapety", "Dock"};
const Icon PAGE_ICONS[] = {Icon::Apps, Icon::Image, Icon::Home, Icon::Monitor};

struct Preview {
	const char *name;
	Image image;
};

class Gallery {
public:
	bool open()
	{
		if (!load_fonts() || !conn_.connect())
			return false;
		theme_ = Theme::load();
		dark_ = theme_.dark;
		int w = min(conn_.screen_width() * 3 / 4, 1040), h = min(conn_.screen_height() * 3 / 4, 680);
		if (!conn_.create(window_, wire::Toplevel, w, h, 640, 420))
			return false;
		conn_.title(window_, "Widżety sys/ (C++)");
		names_.push(Str("Terminal"));
		names_.push(Str("Krypta"));
		names_.push(Str("Notatki"));
		names_.push(Str("Pliki"));
		names_.push(Str("Ustawienia"));
		names_.push(Str("Muzyka"));
		names_.push(Str("Przeglądarka"));
		return true;
	}

	void run()
	{
		dirty_ = true;
		while (!closed_) {
			uint64_t now = now_ms();
			uint64_t wait = dock_ && dock_->animating(now) ? 16 : 500;
			wire::Event e;
			if (conn_.next(e, wait)) {
				handle(e);
				while (conn_.next(e, 0))
					handle(e);
			}
			if (closed_)
				break;
			now = now_ms();
			if (dirty_ || input_.active() || (dock_ && dock_->animating(now)) || input_.inside) {
				render(now);
				dirty_ = false;
			}
			input_.end_frame();
		}
		conn_.destroy(window_);
	}

private:
	void handle(const wire::Event &e)
	{
		switch (e.type) {
		case wire::EventType::Configure:
			if (e.width > 0 && e.height > 0 && e.width <= conn_.screen_width() && e.height <= conn_.screen_height()) {
				window_.width = e.width, window_.height = e.height;
				delete dock_;
				dock_ = nullptr;
				dirty_ = true;
			}
			break;
		case wire::EventType::Close:
			closed_ = true;
			break;
		default:
			if (input_.feed(e))
				dirty_ = true;
		}
	}

	void sidebar(Ui &ui, Rect r)
	{
		const Palette &p = theme_.palette;
		ui.canvas.fill_rect(r, p.surface_alt);
		ui.canvas.fill_rect({r.right() - 1, r.y, 1, r.h}, p.border);
		ui.heading({r.x + 18, r.y + 16, r.w - 36, 28}, "sys/");
		ui.dim({r.x + 18, r.y + 42, r.w - 36, 18}, "biblioteki pulpitu");
		for (int i = 0; i < (int)Page::Count; i++) {
			Rect row{r.x + 10, r.y + 80 + i * 40, r.w - 20, 36};
			Response res = ui.interact(child(id("page"), i), row);
			if (res.clicked) {
				page_ = (Page)i;
				dirty_ = true;
			}
			if (i == (int)page_)
				ui.canvas.fill_rounded(row, theme_.metrics.radius_small, with_alpha(p.accent, 0x50));
			else if (res.hovered)
				ui.canvas.fill_rounded(row, theme_.metrics.radius_small, p.hover);
			if (res.hovered)
				ui.hand();
			draw_icon(ui.canvas, PAGE_ICONS[i], {row.x + 10, row.y + 8, 20, 20}, p.text);
			ui.text({row.x + 40, row.y, row.w - 48, row.h}, PAGE_NAMES[i], theme_.metrics.font, Weight::Medium, p.text);
		}
		ui.dim({r.x + 18, r.bottom() - 30, r.w - 36, 18}, dark_ ? "motyw: ciemny" : "motyw: jasny");
	}

	void widgets(Ui &ui, Rect r)
	{
		int col_w = (r.w - 24) / 2;
		Rect left{r.x, r.y, col_w, r.h}, right{r.x + col_w + 24, r.y, col_w, r.h};
		int y = left.y;
		ui.heading({left.x, y, left.w, 26}, "Kontrolki");
		y += 40;
		if (ui.button({left.x, y, 140, 34}, "Zwykły"))
			clicks_++;
		if (ui.button({left.x + 150, y, 140, 34}, "Główny", true))
			clicks_ += 10;
		y += 46;
		Str count = Str::format("Kliknięcia: %d", clicks_);
		ui.label({left.x, y, left.w, 20}, count.c_str());
		y += 32;
		if (ui.switch_row({left.x, y, min(left.w, 300), 30}, "Tryb ciemny", dark_)) {
			Color accent = theme_.palette.accent;
			theme_ = dark_ ? Theme::dark_theme() : Theme::light_theme();
			theme_.with_accent(accent);
		}
		y += 40;
		ui.checkbox({left.x, y, left.w, 26}, "Pokaż cienie", theme_.shadows);
		y += 34;
		ui.checkbox({left.x, y, left.w, 26}, "Animacje", theme_.animations);
		y += 44;
		Str label = Str::format("Głośność: %d%%", volume_);
		ui.dim({left.x, y, left.w, 18}, label.c_str());
		y += 22;
		ui.slider(id("volume"), {left.x, y, min(left.w, 300), 24}, volume_, 0, 100);
		y += 36;
		ui.progress({left.x, y, min(left.w, 300), 8}, volume_, 100);

		y = right.y;
		ui.heading({right.x, y, right.w, 26}, "Tekst i listy");
		y += 40;
		TextEdit edit = ui.text_field(id("name"), {right.x, y, right.w, 38}, name_, "Wpisz coś i naciśnij Enter");
		if (edit == TextEdit::Submitted && !name_.empty()) {
			names_.push(name_);
			name_.clear();
		}
		y += 50;
		Rect list{right.x, y, right.w, min(r.bottom() - y, 7 * theme_.metrics.control_height)};
		ui.canvas.fill_rounded(list, theme_.metrics.radius_small, theme_.palette.surface_alt);
		int chosen = ui.list(id("apps"), list.inset(4), names_.data(), (int)names_.size(), selected_, scroll_);
		if (chosen >= 0)
			status_ = Str::format("Wybrano: %s", names_[chosen].c_str());
		if (!status_.empty())
			ui.dim({right.x, list.bottom() + 8, right.w, 18}, status_.c_str());
	}

	void icons(Ui &ui, Rect r)
	{
		ui.heading({r.x, r.y, r.w, 26}, "Ikony wektorowe");
		int cell = 96, cols = max(r.w / cell, 1);
		for (int i = 0; i < (int)Icon::Count; i++) {
			Rect c{r.x + (i % cols) * cell, r.y + 44 + (i / cols) * cell, cell, cell};
			if (c.bottom() > r.bottom())
				break;
			Response res = ui.interact(child(id("icon"), i), c);
			if (res.hovered)
				ui.canvas.fill_rounded(c.inset(4), theme_.metrics.radius_small, theme_.palette.hover);
			draw_icon(ui.canvas, (Icon)i, {c.x + (cell - 32) / 2, c.y + 16, 32, 32}, theme_.palette.text);
			ui.text({c.x + 2, c.y + 58, cell - 4, 20}, icon_name((Icon)i), theme_.metrics.font_small, Weight::Regular, theme_.palette.text_dim, Align::Center);
		}
	}

	void wallpapers(Ui &ui, Rect r)
	{
		ui.heading({r.x, r.y, r.w, 26}, "Generatory tapet");
		if (previews_.empty()) {
			previews_.push({"night_sky", night_sky(THUMB_W, THUMB_H, 7)});
			previews_.push({"gradient_mesh", gradient_mesh(THUMB_W, THUMB_H, rgb(0x1B1035), rgb(0x3B1D6E), rgb(0x0E3B4A), rgb(0x120B24))});
			previews_.push({"gradient_linear", gradient_linear(THUMB_W, THUMB_H, rgb(0x0F2027), rgb(0x2C5364), 160)});
			previews_.push({"gradient_radial", gradient_radial(THUMB_W, THUMB_H, rgb(0x44337A), rgb(0x0B0A18))});
			previews_.push({"night_sky (ziarno 21)", night_sky(THUMB_W, THUMB_H, 21)});
			Wallpaper configured = Wallpaper::load();
			previews_.push({"/etc/sys/wallpaper.conf", configured.render(THUMB_W, THUMB_H)});
		}
		int cols = max((r.w + 16) / (THUMB_W + 16), 1);
		for (int i = 0; i < (int)previews_.size(); i++) {
			int x = r.x + (i % cols) * (THUMB_W + 16), y = r.y + 44 + (i / cols) * (THUMB_H + 40);
			if (y + THUMB_H > r.bottom())
				break;
			Rect frame{x, y, THUMB_W, THUMB_H};
			ui.canvas.shadow(frame, 10, 14, theme_.palette.shadow, 0, 4);
			Rect old = ui.canvas.set_clip(frame.intersect(ui.canvas.clip()));
			ui.canvas.blit(previews_[i].image, x, y);
			ui.canvas.set_clip(old);
			ui.canvas.stroke_rounded(frame, 4, 1, theme_.palette.border);
			ui.dim({x, y + THUMB_H + 6, THUMB_W, 18}, previews_[i].name);
		}
	}

	void dock_page(Ui &ui, Rect r, uint64_t now)
	{
		ui.heading({r.x, r.y, r.w, 26}, "Dock (sys/dock.hpp)");
		ui.dim({r.x, r.y + 30, r.w, 18}, "Najedź kursorem: powiększenie, dymki i wskaźniki okien.");
		Rect stage{r.x, r.y + 60, r.w, r.h - 60};
		if (!dock_) {
			dock_ = new Dock(stage);
			Catalog catalog;
			catalog.load();
			Vec<App> apps = catalog.apps;
			if (apps.empty()) {
				App a;
				a.id = "terminal", a.name = "Terminal", a.exec = "/usr/bin/kterm", a.icon = Icon::Terminal, a.color = rgb(0x3B3F5C);
				apps.push(a);
			}
			App music, files;
			music.id = "music", music.name = "Muzyka", music.exec = "-", music.icon = Icon::Music, music.color = rgb(0xC2410C);
			files.id = "files", files.name = "Pliki", files.exec = "-", files.icon = Icon::Folder, files.color = rgb(0x2563EB);
			apps.push(music);
			apps.push(files);
			dock_->set_pinned(apps);
			Vec<wire::WindowInfo> fake;
			wire::WindowInfo w;
			w.id = 1, w.owner = 1, w.title = "Okno demonstracyjne", w.focused = true;
			fake.push(w);
			Launcher l;
			l.identify(1, apps[0].id.c_str());
			dock_->sync(fake, l);
		}
		ui.canvas.fill_rounded(stage, theme_.metrics.radius, gradient_paint());
		DockAction a = dock_->handle(input_, now);
		if (a.kind != DockAction::Kind::None)
			status_ = Str::format("Akcja docka: %d", (int)a.kind);
		Rect old = ui.canvas.set_clip(stage.intersect(ui.canvas.clip()));
		dock_->draw(ui.canvas, theme_, now);
		ui.canvas.set_clip(old);
		if (!status_.empty())
			ui.dim({r.x, r.bottom() - 20, r.w, 18}, status_.c_str());
	}

	Paint gradient_paint() const { return Paint::vertical(rgb(0x1B1035), rgb(0x0E3B4A)); }

	void render(uint64_t now)
	{
		Canvas canvas = window_.canvas();
		Rect all{0, 0, window_.width, window_.height};
		canvas.fill_rect(all, theme_.palette.surface);
		Ui ui(canvas, theme_, input_, state_);
		sidebar(ui, {0, 0, SIDEBAR, all.h});
		Rect content = Rect{SIDEBAR, 0, all.w - SIDEBAR, all.h}.inset(24);
		switch (page_) {
		case Page::Widgets:
			widgets(ui, content);
			break;
		case Page::Icons:
			icons(ui, content);
			break;
		case Page::Wallpapers:
			wallpapers(ui, content);
			break;
		default:
			dock_page(ui, content, now);
		}
		ui.finish();
		if (state_.cursor != cursor_) {
			cursor_ = state_.cursor;
			conn_.cursor(window_, cursor_);
		}
		conn_.commit(window_);
	}

	wire::Connection conn_;
	wire::Surface window_;
	Theme theme_;
	Input input_;
	UiState state_;
	Page page_ = Page::Widgets;
	Vec<Str> names_;
	Vec<Preview> previews_;
	Dock *dock_ = nullptr;
	Str name_;
	Str status_;
	wire::Cursor cursor_ = wire::Arrow;
	int clicks_ = 0;
	int volume_ = 40;
	int selected_ = 0;
	int scroll_ = 0;
	bool dark_ = true;
	bool closed_ = false;
	bool dirty_ = false;
};

}

int main()
{
	Gallery g;
	if (!g.open()) {
		fprintf(stderr, "sysgallery: brak kompozytora lub czcionek w /usr/share/fonts\n");
		return 1;
	}
	g.run();
	return 0;
}
