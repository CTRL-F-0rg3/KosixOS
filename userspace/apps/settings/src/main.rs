#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use accounts::{NewUser, User};
use rt::i18n::{self, Lang, tr, trf};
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
    Users,
    Language,
    Network,
    System,
}

const PAGES: [(Page, &str); 6] = [
    (Page::Look, "Wygląd"),
    (Page::Wallpaper, "Tapeta"),
    (Page::Users, "Użytkownicy"),
    (Page::Language, "Język"),
    (Page::Network, "Sieć"),
    (Page::System, "O systemie"),
];

/// Form of the Users page. Changes go through authd, which wants the
/// password of the administrator making them (root needs none).
#[derive(Default)]
struct Accounts {
    users: Vec<User>,
    selected: usize,
    scroll: i32,
    login: String,
    full_name: String,
    password: String,
    repeat: String,
    admin: bool,
    new_password: String,
    my_password: String,
}

impl Accounts {
    fn load() -> Accounts {
        Accounts { users: accounts::login_users(), ..Accounts::default() }
    }

    fn selected(&self) -> Option<&User> {
        self.users.get(self.selected)
    }
}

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
    accounts: Accounts,
    lang: usize,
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
    let mut s = format!("{}\n", tr("Interfejsy"));
    s.push_str(&read("net:/interfaces"));
    s.push_str(&format!("\n{}\n", tr("Trasy")));
    s.push_str(&read("net:/routes"));
    s.push_str(&format!("\n{}\n", tr("Serwery DNS")));
    s.push_str(&read("/etc/resolv.conf"));
    s
}

fn system_report() -> String {
    let memory = read("sys:/memory");
    let field = |name: &str| memory.lines().find_map(|l| l.strip_prefix(name)).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
    let mib = |b: u64| b / (1024 * 1024);
    let used = format!("{}", mib(field("zajete=")));
    let total = format!("{}", mib(field("razem=")));
    let procs = format!("{}", read("sys:/proc").lines().count().saturating_sub(1));
    format!(
        "{}{} {}{} {}{}\n{}\n{}\n",
        read("sys:/version"),
        tr("Komputer:"),
        read("sys:/hostname"),
        tr("Czas pracy:"),
        read("sys:/uptime"),
        trf("Pamięć: {} MiB zajęte z {} MiB", &[&used, &total]),
        trf("Użytkownik: {}", &[rt::env::var("USER").unwrap_or("?")]),
        trf("Procesy: {}", &[&procs]),
    )
}

fn outcome(result: rt::fs::Result<()>, done: &str) -> String {
    match result {
        Ok(()) => String::from(tr(done)),
        Err(rt::fs::Error::Denied) => String::from(tr("Odmowa: potrzebne hasło administratora (konto z grupy wheel).")),
        Err(e) => trf("Nie udało się: {}", &[e.message()]),
    }
}

impl Settings {
    fn save_look(&mut self) {
        self.status = match rt::fs::write(THEME_PATH, self.look.text().as_bytes()) {
            Ok(()) => String::from(tr("Zapisano. Nowe okna użyją tego wyglądu, pulpit po ponownym zalogowaniu.")),
            Err(e) => trf("Nie można zapisać {}: {} (potrzebne uprawnienia administratora)", &[THEME_PATH, e.message()]),
        };
    }

    fn save_wallpaper(&mut self) {
        let text = format!("source = {}\nfit = fill\ndim = 0\nblur = 0\n", WALLPAPERS[self.wallpaper].1);
        self.status = match rt::fs::write(WALLPAPER_PATH, text.as_bytes()) {
            Ok(()) => trf("Tapeta „{}” zapisana.", &[tr(WALLPAPERS[self.wallpaper].0)]),
            Err(e) => trf("Nie można zapisać {}: {}", &[WALLPAPER_PATH, e.message()]),
        };
    }

    fn sidebar(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        let mut col = Column::new(area.inset(12), 4);
        ui.heading(col.next(36), tr("Ustawienia"));
        col.skip(8);
        for (page, name) in PAGES {
            let r = col.next(36);
            let resp = ui.interact(id(name), r);
            if resp.clicked && page != self.page {
                self.page = page;
                self.status.clear();
                self.scroll = 0;
                match page {
                    Page::Users => self.accounts = Accounts::load(),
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
            ui.text(r.inset_x(12), tr(name), ui.theme.metrics.font, Weight::Medium, p.text, Align::Left);
        }
    }

    fn look_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(32), tr("Wygląd"));
        ui.dim(col.next(20), tr("Motyw, kolor akcentu i zachowanie okien."));
        col.skip(8);
        let mut row = Row::new(col.next(40), 8);
        if ui.button_with(id("mode.dark"), row.next(120), tr("Ciemny"), self.look.dark).clicked {
            self.look.dark = true;
        }
        if ui.button_with(id("mode.light"), row.next(120), tr("Jasny"), !self.look.dark).clicked {
            self.look.dark = false;
        }
        col.skip(6);
        ui.label(col.next(22), tr("Kolor akcentu"));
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
        ui.label(col.next(22), &trf("Zaokrąglenie rogów: {} px", &[&format!("{}", self.look.radius)]));
        ui.slider(id("radius"), col.next(28).with_w(320), &mut self.look.radius, 0, 24);
        col.skip(4);
        ui.switch(col.next(32).with_w(320), tr("Animacje"), &mut self.look.animations);
        ui.switch(col.next(32).with_w(320), tr("Cienie okien"), &mut self.look.shadows);
        ui.switch(col.next(32).with_w(320), tr("Przyciski okna po prawej"), &mut self.look.buttons_right);
        col.skip(10);
        let preview = col.next(90).with_w(320);
        let radius = self.look.radius;
        let (bg, fg) = if self.look.dark { (Color::hex(0x1C1B26), Color::hex(0xECEAF5)) } else { (Color::hex(0xF4F3F8), Color::hex(0x1C1B26)) };
        ui.canvas.fill_rounded(preview, radius, bg);
        ui.canvas.fill_rounded(Rect::new(preview.x, preview.y, preview.w, 26), sys_app::vise::Radii::top(radius), self.look.accent);
        ui.text(Rect::new(preview.x + 12, preview.y + 34, preview.w - 24, 20), tr("Podgląd okna"), 14, Weight::Medium, fg, Align::Left);
        ui.text(Rect::new(preview.x + 12, preview.y + 56, preview.w - 24, 20), tr("Tak będą wyglądać aplikacje."), 12, Weight::Regular, fg, Align::Left);
        col.skip(12);
        if ui.primary(col.next(36).with_w(160), tr("Zapisz")) {
            self.save_look();
        }
    }

    fn wallpaper_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(32), tr("Tapeta"));
        ui.dim(col.next(20), tr("Wzory generowane przez system, zapisywane w /etc/sys/wallpaper.conf."));
        col.skip(8);
        let names: Vec<&str> = WALLPAPERS.iter().map(|(n, _)| tr(n)).collect();
        let mut selected = self.wallpaper;
        ui.list(id("wallpapers"), col.next(WALLPAPERS.len() as i32 * 36 + 8).with_w(360), &names, &mut selected, &mut self.scroll);
        self.wallpaper = selected;
        col.skip(6);
        ui.dim(col.next(20), &trf("Źródło: {}", &[WALLPAPERS[self.wallpaper].1]));
        col.skip(8);
        if ui.primary(col.next(36).with_w(160), tr("Ustaw tapetę")) {
            self.save_wallpaper();
        }
    }

    fn report_page(&mut self, ui: &mut Ui, mut col: Column, title: &str, network: bool) {
        ui.heading(col.next(32), tr(title));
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
        if ui.button(row.next(120), tr("Odśwież")) {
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

impl Settings {
    fn users_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(32), tr("Użytkownicy"));
        ui.dim(col.next(20), tr("Konta, które mogą się logować. Administratorzy mogą używać sudo."));
        col.skip(6);
        let half = (col.rest().w - 24) / 2;
        let top = col.next(0).y;
        let mut left = Column::new(Rect::new(col.rest().x, top, half, col.rest().h), 6);
        let mut right = Column::new(Rect::new(col.rest().x + half + 24, top, half, col.rest().h), 6);

        let a = &mut self.accounts;
        let names: Vec<String> = a
            .users
            .iter()
            .map(|u| if u.is_admin() { format!("{} ({}) · {}", u.display_name(), u.name, tr("administrator")) } else { format!("{} ({})", u.display_name(), u.name) })
            .collect();
        let items: Vec<&str> = names.iter().map(String::as_str).collect();
        let list_h = (items.len() as i32 * 36 + 8).clamp(44, 188);
        ui.list(id("users"), left.next(list_h), &items, &mut a.selected, &mut a.scroll);
        left.skip(4);
        ui.secret_field(id("users.mine"), left.next(34), &mut a.my_password, tr("Twoje hasło (administratora)"));
        left.skip(4);
        let selected = a.selected().cloned();
        if let Some(user) = &selected {
            let mut row = Row::new(left.next(36), 8);
            let toggle = if user.is_admin() { tr("Odbierz administratora") } else { tr("Nadaj administratora") };
            if ui.button(row.next(190), toggle) {
                let r = accounts::auth::set_admin(&a.my_password, &user.name, !user.is_admin());
                self.status = outcome(r, "Zmieniono uprawnienia.");
                self.accounts.users = accounts::login_users();
            }
            if ui.button(row.next(100), tr("Usuń")) {
                let r = accounts::auth::remove_user(&self.accounts.my_password, &user.name);
                self.status = outcome(r, "Usunięto konto i jego katalog domowy.");
                self.accounts.users = accounts::login_users();
                self.accounts.selected = 0;
            }
            let a = &mut self.accounts;
            ui.secret_field(id("users.reset"), left.next(34), &mut a.new_password, tr("Nowe hasło dla zaznaczonego konta"));
            if ui.button(left.next(36).with_w(190), tr("Zmień hasło")) {
                let r = accounts::auth::set_password(&a.my_password, &user.name, &a.new_password);
                a.new_password.clear();
                self.status = outcome(r, "Hasło zmienione.");
            }
        }

        let a = &mut self.accounts;
        ui.label(right.next(22), tr("Nowe konto"));
        ui.text_field(id("users.login"), right.next(34), &mut a.login, tr("Login (małe litery, cyfry, - i _)"));
        ui.text_field(id("users.name"), right.next(34), &mut a.full_name, tr("Imię i nazwisko"));
        ui.secret_field(id("users.pass"), right.next(34), &mut a.password, tr("Hasło"));
        ui.secret_field(id("users.repeat"), right.next(34), &mut a.repeat, tr("Powtórz hasło"));
        ui.checkbox(right.next(30), tr("Administrator (może używać sudo)"), &mut a.admin);
        if ui.primary(right.next(36).with_w(190), tr("Dodaj użytkownika")) {
            self.status = if !accounts::valid_name(&a.login) {
                String::from(tr("Niepoprawny login: małe litery, cyfry, '_' i '-', zaczyna się literą."))
            } else if a.password.is_empty() || a.password != a.repeat {
                String::from(tr("Hasła są puste albo się różnią."))
            } else {
                let new = NewUser { name: &a.login, full_name: &a.full_name, password: &a.password, admin: a.admin };
                let r = accounts::auth::add_user(&a.my_password, &new);
                if r.is_ok() {
                    *a = Accounts { my_password: core::mem::take(&mut a.my_password), ..Accounts::load() };
                }
                outcome(r, "Konto utworzone.")
            };
        }
    }

    fn language_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(32), tr("Język"));
        ui.dim(col.next(20), tr("Język interfejsu całego systemu i ekranu logowania."));
        col.skip(8);
        let names: Vec<&str> = i18n::LANGUAGES.iter().map(|l| l.native_name()).collect();
        let mut scroll = 0;
        ui.list(id("languages"), col.next(names.len() as i32 * 36 + 8).with_w(320), &names, &mut self.lang, &mut scroll);
        col.skip(6);
        ui.secret_field(id("lang.password"), col.next(34).with_w(320), &mut self.accounts.my_password, tr("Twoje hasło (administratora)"));
        col.skip(6);
        if ui.primary(col.next(36).with_w(200), tr("Zastosuj")) {
            let lang: Lang = i18n::LANGUAGES[self.lang];
            let r = accounts::auth::set_system_lang(&self.accounts.my_password, lang);
            self.status = outcome(r, "Zapisano. Nowy język zobaczysz po ponownym zalogowaniu.");
        }
    }
}

impl App for Settings {
    fn title(&self) -> String {
        String::from(tr("Ustawienia"))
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
            Page::Users => self.users_page(ui, col),
            Page::Language => self.language_page(ui, col),
            Page::Network => self.report_page(ui, col, "Sieć", true),
            Page::System => self.report_page(ui, col, "O systemie", false),
        }
        if self.page != shown { Control::Redraw } else { Control::Continue }
    }
}

fn main() {
    let mut app = Settings {
        page: Page::Look,
        accounts: Accounts::default(),
        lang: i18n::LANGUAGES.iter().position(|&l| l == i18n::system_lang()).unwrap_or(0),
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
