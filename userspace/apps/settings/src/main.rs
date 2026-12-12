#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use sys_app::sys_theme::{Theme, pairs, parse_bool, parse_color};
use sys_app::sys_widgets::{Column, Row, Ui, id};
use sys_app::vise::{Align, Color, Rect, Weight};
use sys_app::{App, Control, Frame, THEME_PATH};

rt::entry!(main);

const WALLPAPER_PATH: &str = "/etc/sys/wallpaper.conf";
const SIDEBAR: i32 = 200;
const ACCENTS: [u32; 8] = [0x8B5CF6, 0x3B82F6, 0x06B6D4, 0x10B981, 0xF59E0B, 0xEF4444, 0xEC4899, 0x64748B];
const WALLPAPERS: [(&str, &str); 8] = [
    ("Mgławica", "nebula: 3"),
    ("Mgławica (inna)", "nebula: 11"),
    ("Nocne niebo", "night: 21"),
    ("Siatka fioletowa", "mesh: #1b1035 #3b1d6e #0e3b4a #120b24"),
    ("Głębia oceanu", "linear: #0f2027 #2c5364 160"),
    ("Poświata", "radial: #44337a #0b0a18"),
    ("Grafit", "solid: #1e1f26"),
    ("Śnieg", "solid: #e8e8ee"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Look,
    Wallpaper,
    Network,
    System,
}

const PAGES: [(Page, &str); 4] = [(Page::Look, "Wygląd"), (Page::Wallpaper, "Tapeta"), (Page::Network, "Sieć"), (Page::System, "O systemie")];

struct Look {
    dark: bool,
    accent: Color,
    radius: i32,
    animations: bool,
    shadows: bool,
    buttons_right: bool,
}

impl Look {
    fn load() -> Look {
        let text = rt::fs::read_to_string(THEME_PATH).unwrap_or_default();
        let theme = Theme::parse(&text);
        let mut look = Look { dark: theme.dark, accent: theme.palette.accent, radius: theme.metrics.radius, animations: theme.animations, shadows: theme.shadows, buttons_right: theme.buttons_right };
        for (k, v) in pairs(&text) {
            match k {
                "accent" => look.accent = parse_color(v).unwrap_or(look.accent),
                "animations" => look.animations = parse_bool(v, look.animations),
                _ => {}
            }
        }
        look
    }

    fn text(&self) -> String {
        let a = self.accent;
        format!(
            "mode = {}\naccent = #{:02x}{:02x}{:02x}\nradius = {}\nblur = 26\nanimations = {}\nshadows = {}\nbuttons = {}\n",
            if self.dark { "dark" } else { "light" },
            a.r(),
            a.g(),
            a.b(),
            self.radius,
            self.animations,
            self.shadows,
            if self.buttons_right { "right" } else { "left" }
        )
    }
}

struct Settings {
    page: Page,
    look: Look,
    wallpaper: usize,
    status: String,
    network: String,
    system: String,
    ping: String,
    scroll: i32,
}

fn read(path: &str) -> String {
    rt::fs::read_to_string(path).unwrap_or_else(|e| format!("({})\n", e.message()))
}

fn current_wallpaper() -> usize {
    let text = rt::fs::read_to_string(WALLPAPER_PATH).unwrap_or_default();
    let source = pairs(&text).find(|(k, _)| *k == "source").map(|(_, v)| String::from(v)).unwrap_or_default();
    WALLPAPERS.iter().position(|(_, spec)| *spec == source).unwrap_or(0)
}

fn network_report() -> String {
    let mut s = String::from("Interfejsy\n");
    s.push_str(&read("net:/interfaces"));
    s.push_str("\nTrasy\n");
    s.push_str(&read("net:/routes"));
    s.push_str("\nSerwery DNS\n");
    s.push_str(&read("/etc/resolv.conf"));
    s
}

fn system_report() -> String {
    let memory = read("sys:/memory");
    let field = |name: &str| memory.lines().find_map(|l| l.strip_prefix(name)).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
    let mib = |b: u64| b / (1024 * 1024);
    format!(
        "{}Komputer: {}Czas pracy: {}Pamięć: {} MiB zajęte z {} MiB\nUżytkownik: {}\nProcesy: {}\n",
        read("sys:/version"),
        read("sys:/hostname"),
        read("sys:/uptime"),
        mib(field("zajete=")),
        mib(field("razem=")),
        rt::env::var("USER").unwrap_or("?"),
        read("sys:/proc").lines().count().saturating_sub(1)
    )
}

impl Settings {
    fn save_look(&mut self) {
        self.status = match rt::fs::write(THEME_PATH, self.look.text().as_bytes()) {
            Ok(()) => String::from("Zapisano. Nowe okna użyją tego wyglądu, pulpit po ponownym zalogowaniu."),
            Err(e) => format!("Nie można zapisać {THEME_PATH}: {} (potrzebne uprawnienia administratora)", e.message()),
        };
    }

    fn save_wallpaper(&mut self) {
        let text = format!("source = {}\nfit = fill\ndim = 0\nblur = 0\n", WALLPAPERS[self.wallpaper].1);
        self.status = match rt::fs::write(WALLPAPER_PATH, text.as_bytes()) {
            Ok(()) => format!("Tapeta „{}” zapisana.", WALLPAPERS[self.wallpaper].0),
            Err(e) => format!("Nie można zapisać {WALLPAPER_PATH}: {}", e.message()),
        };
    }

    fn sidebar(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        let mut col = Column::new(area.inset(12), 4);
        ui.heading(col.next(36), "Ustawienia");
        col.skip(8);
        for (page, name) in PAGES {
            let r = col.next(36);
            let resp = ui.interact(id(name), r);
            if resp.clicked && page != self.page {
                self.page = page;
                self.status.clear();
                self.scroll = 0;
                match page {
                    Page::Network => self.network = network_report(),
                    Page::System => self.system = system_report(),
                    _ => {}
                }
            }
            if page == self.page {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.accent.fade(70));
            } else if resp.hovered {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.hover);
                ui.hand();
            }
            ui.text(r.inset_x(12), name, ui.theme.metrics.font, Weight::Medium, p.text, Align::Left);
        }
    }

    fn look_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(32), "Wygląd");
        ui.dim(col.next(20), "Motyw, kolor akcentu i zachowanie okien.");
        col.skip(8);
        let mut row = Row::new(col.next(40), 8);
        if ui.button_with(id("mode.dark"), row.next(120), "Ciemny", self.look.dark).clicked {
            self.look.dark = true;
        }
        if ui.button_with(id("mode.light"), row.next(120), "Jasny", !self.look.dark).clicked {
            self.look.dark = false;
        }
        col.skip(6);
        ui.label(col.next(22), "Kolor akcentu");
        let mut row = Row::new(col.next(40), 10);
        for (i, &hex) in ACCENTS.iter().enumerate() {
            let r = row.next(36);
            let color = Color::hex(hex);
            if ui.interact(sys_app::sys_widgets::child(id("accent"), i), r).clicked {
                self.look.accent = color;
            }
            ui.canvas.fill_rounded(r, 18, color);
            if color == self.look.accent {
                ui.canvas.stroke_rounded(r.inset(-3), 21, 2, ui.theme.palette.text);
            }
        }
        col.skip(6);
        ui.label(col.next(22), &format!("Zaokrąglenie rogów: {} px", self.look.radius));
        ui.slider(id("radius"), col.next(28).with_w(320), &mut self.look.radius, 0, 24);
        col.skip(4);
        ui.switch(col.next(32).with_w(320), "Animacje", &mut self.look.animations);
        ui.switch(col.next(32).with_w(320), "Cienie okien", &mut self.look.shadows);
        ui.switch(col.next(32).with_w(320), "Przyciski okna po prawej", &mut self.look.buttons_right);
        col.skip(10);
        let preview = col.next(90).with_w(320);
        let radius = self.look.radius;
        let (bg, fg) = if self.look.dark { (Color::hex(0x1C1B26), Color::hex(0xECEAF5)) } else { (Color::hex(0xF4F3F8), Color::hex(0x1C1B26)) };
        ui.canvas.fill_rounded(preview, radius, bg);
        ui.canvas.fill_rounded(Rect::new(preview.x, preview.y, preview.w, 26), sys_app::vise::Radii::top(radius), self.look.accent);
        ui.text(Rect::new(preview.x + 12, preview.y + 34, preview.w - 24, 20), "Podgląd okna", 14, Weight::Medium, fg, Align::Left);
        ui.text(Rect::new(preview.x + 12, preview.y + 56, preview.w - 24, 20), "Tak będą wyglądać aplikacje.", 12, Weight::Regular, fg, Align::Left);
        col.skip(12);
        if ui.primary(col.next(36).with_w(160), "Zapisz") {
            self.save_look();
        }
    }

    fn wallpaper_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(32), "Tapeta");
        ui.dim(col.next(20), "Wzory generowane przez system, zapisywane w /etc/sys/wallpaper.conf.");
        col.skip(8);
        let names: Vec<&str> = WALLPAPERS.iter().map(|(n, _)| *n).collect();
        let mut selected = self.wallpaper;
        ui.list(id("wallpapers"), col.next(WALLPAPERS.len() as i32 * 36 + 8).with_w(360), &names, &mut selected, &mut self.scroll);
        self.wallpaper = selected;
        col.skip(6);
        ui.dim(col.next(20), &format!("Źródło: {}", WALLPAPERS[self.wallpaper].1));
        col.skip(8);
        if ui.primary(col.next(36).with_w(160), "Ustaw tapetę") {
            self.save_wallpaper();
        }
    }

    fn report_page(&mut self, ui: &mut Ui, mut col: Column, title: &str, network: bool) {
        ui.heading(col.next(32), title);
        col.skip(6);
        let report = if network { self.network.clone() } else { self.system.clone() };
        for line in report.lines() {
            let r = col.next(20);
            let bold = !line.starts_with(' ') && !line.contains(':') && !line.is_empty() && network;
            let p = ui.theme.palette;
            ui.text(r, line, 13, if bold { Weight::Bold } else { Weight::Mono }, if bold { p.text } else { p.text_dim }, Align::Left);
        }
        col.skip(10);
        let mut row = Row::new(col.next(36), 8);
        if ui.button(row.next(120), "Odśwież") {
            self.network = network_report();
            self.system = system_report();
        }
        if network && ui.button(row.next(160), "Ping 1.1.1.1") {
            self.ping = read("net:/ping/1.1.1.1");
        }
        if network {
            for line in self.ping.lines() {
                ui.dim(col.next(18), line);
            }
        }
    }
}

impl App for Settings {
    fn title(&self) -> String {
        String::from("Ustawienia")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let shown = self.page;
        self.sidebar(ui, Rect::new(area.x, area.y, SIDEBAR, area.h));
        let content = Rect::new(area.x + SIDEBAR, area.y, area.w - SIDEBAR, area.h).inset(24);
        let mut col = Column::new(content, 6);
        if !self.status.is_empty() {
            let r = Rect::new(content.x, content.bottom() - 24, content.w, 24);
            ui.text(r, &self.status.clone(), 13, Weight::Medium, ui.theme.palette.accent, Align::Left);
            col = Column::new(Rect::new(content.x, content.y, content.w, content.h - 30), 6);
        }
        match self.page {
            Page::Look => self.look_page(ui, col),
            Page::Wallpaper => self.wallpaper_page(ui, col),
            Page::Network => self.report_page(ui, col, "Sieć", true),
            Page::System => self.report_page(ui, col, "O systemie", false),
        }
        if self.page != shown { Control::Redraw } else { Control::Continue }
    }
}

fn main() {
    let mut app = Settings {
        page: Page::Look,
        look: Look::load(),
        wallpaper: current_wallpaper(),
        status: String::new(),
        network: String::new(),
        system: String::new(),
        ping: String::new(),
        scroll: 0,
    };
    sys_app::run(&mut app, 860, 600);
}
