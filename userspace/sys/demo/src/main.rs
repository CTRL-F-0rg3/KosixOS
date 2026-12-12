#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use rt::println;
use rt::time::{DateTime, now_ms};
use sys_dock::{Action as DockAction, Config as DockConfig, Dock, Edge};
use sys_panel::{Action as PanelAction, Panel, Status, Toasts, Tray, date_text};
use sys_shell::{Catalog, Desktop, Launcher, keys};
use sys_theme::Theme;
use sys_wallpaper::{Source, Wallpaper};
use sys_widgets::icons::Icon;
use sys_widgets::{AppGrid, Column, GridResult, Input, Menu, MenuItem, MenuResult, Ui, UiState, id};
use vise::Rect;
use wire::Event;

rt::entry!(main);

static REGULAR: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Medium.ttf");
static BOLD: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");

const THEME_PATH: &str = "/etc/sys/theme.conf";
const WALLPAPER_PATH: &str = "/etc/sys/wallpaper.conf";
const PANEL_HEIGHT: i32 = 36;
const WORKSPACES: usize = 4;
const TRAY_SETTINGS: u64 = 1;
const TRAY_POWER: u64 = 2;
const BIND_CLOSE: u64 = 100;
const BIND_LAUNCHER: u64 = 101;
const BIND_WORKSPACE: u64 = 110;
const IDLE_MS: u64 = 1000;
const UTC_OFFSET_MIN: i32 = 60;

enum Popup {
    None,
    Grid,
    Menu { menu: Menu, item: usize },
    Settings,
}

struct Settings {
    dark: bool,
    animations: bool,
    radius: i32,
    wallpaper: usize,
}

struct Shell {
    desk: Desktop,
    catalog: Catalog,
    launcher: Launcher,
    panel: Panel,
    dock: Dock,
    toasts: Toasts,
    grid: AppGrid,
    popup: Popup,
    input: Input,
    ui: UiState,
    settings: Settings,
    wallpapers: Vec<Wallpaper>,
    drawn: Vec<Rect>,
    minute: u32,
    dirty: bool,
}

fn wallpaper_presets(configured: Wallpaper) -> Vec<Wallpaper> {
    let mut list = vec![configured];
    for spec in ["night: 21", "mesh: #1b1035 #3b1d6e #0e3b4a #120b24", "linear: #0f2027 #2c5364 160", "radial: #44337a #0b0a18"] {
        if let Some(source) = Source::parse(spec) {
            list.push(Wallpaper { source, ..Wallpaper::default() });
        }
    }
    list
}

impl Shell {
    fn new(desk: Desktop) -> Shell {
        let catalog = Catalog::load(sys_shell::apps::APPS_DIR);
        let screen = desk.screen;
        let mut dock = Dock::new(screen, DockConfig { edge: Edge::Bottom, ..DockConfig::default() });
        dock.set_pinned(catalog.pinned());
        let mut panel = Panel::new(screen, PANEL_HEIGHT);
        panel.tray = vec![
            Tray { id: TRAY_SETTINGS, icon: Icon::Settings, label: None },
            Tray { id: TRAY_POWER, icon: Icon::Power, label: None },
        ];
        let configured = rt::fs::read_to_string(WALLPAPER_PATH).map(|t| Wallpaper::parse(&t)).unwrap_or_default();
        let theme = desk.theme.clone();
        let mut shell = Shell {
            desk,
            catalog,
            launcher: Launcher::default(),
            panel,
            dock,
            toasts: Toasts::default(),
            grid: AppGrid::default(),
            popup: Popup::None,
            input: Input::default(),
            ui: UiState::default(),
            settings: Settings { dark: theme.dark, animations: theme.animations, radius: theme.metrics.radius, wallpaper: 0 },
            wallpapers: wallpaper_presets(configured),
            drawn: Vec::new(),
            minute: u32::MAX,
            dirty: true,
        };
        shell.apply_wallpaper();
        shell.reserve();
        shell.bind_keys();
        shell.sync_windows();
        shell
    }

    fn apply_wallpaper(&mut self) {
        let s = self.desk.screen;
        let img = self.wallpapers[self.settings.wallpaper].render_or_default(s.w, s.h);
        self.desk.set_wallpaper(&img);
        self.dirty = true;
    }

    fn reserve(&self) {
        let dock = self.dock.reserved();
        let area = self.desk.work_area(PANEL_HEIGHT, dock.h, 0, 0);
        self.desk.reserve(area.inset(8), 10);
    }

    fn bind_keys(&self) {
        self.desk.bind(BIND_CLOSE, keys::LOGO, keys::Q);
        self.desk.bind(BIND_LAUNCHER, keys::LOGO, keys::SPACE);
        for n in 0..WORKSPACES {
            self.desk.bind(BIND_WORKSPACE + n as u64, keys::LOGO, keys::digit(n));
        }
    }

    fn sync_windows(&mut self) {
        let owners = self.desk.owners();
        self.launcher.identify(&owners, &self.catalog);
        let (launcher, catalog) = (&self.launcher, &self.catalog);
        self.dock.sync(&self.desk.windows, |pid| launcher.app_of(pid).and_then(|id| catalog.find(&id).cloned()));
        self.dirty = true;
    }

    fn status(&self) -> Status {
        let s = self.desk.state;
        Status {
            workspace: s.workspace,
            workspaces: WORKSPACES,
            occupied: s.occupied,
            title: self.desk.focused_title(),
            time: Some(DateTime::now(UTC_OFFSET_MIN)),
        }
    }

    fn notify(&mut self, title: &str, body: &str, icon: Icon) {
        self.toasts.push(title, body, icon, now_ms(), 3500);
        self.dirty = true;
    }

    fn launch(&mut self, index: usize) {
        let Some(app) = self.catalog.apps.get(index).cloned() else { return };
        match self.launcher.launch(&app) {
            Ok(_) => self.notify(&app.name, "Uruchamianie…", app.icon),
            Err(e) => self.notify(&app.name, &format!("Nie udało się uruchomić: {e:?}"), Icon::Info),
        }
    }

    fn open_popup(&mut self, popup: Popup) {
        let keyboard = matches!(popup, Popup::Grid);
        if keyboard {
            self.grid.reset();
            self.ui.set_focus(None);
        }
        self.popup = popup;
        self.desk.grab_keyboard(keyboard);
        self.dirty = true;
    }

    fn close_popup(&mut self) {
        self.open_popup(Popup::None);
    }

    fn handle_event(&mut self, event: &Event) {
        match *event {
            Event::Windows => self.sync_windows(),
            Event::State(_) => self.dirty = true,
            Event::Super => {
                if matches!(self.popup, Popup::Grid) { self.close_popup() } else { self.open_popup(Popup::Grid) }
            }
            Event::Bind(BIND_CLOSE) => self.desk.conn.wm(wire::WM_CLOSE, 0, 0),
            Event::Bind(BIND_LAUNCHER) => self.open_popup(Popup::Grid),
            Event::Bind(b) if (BIND_WORKSPACE..BIND_WORKSPACE + WORKSPACES as u64).contains(&b) => self.desk.workspace((b - BIND_WORKSPACE) as usize),
            _ => {
                if self.input.feed(event) {
                    self.dirty = true;
                }
            }
        }
    }

    fn dock_action(&mut self, action: DockAction) {
        match action {
            DockAction::Launch(app) => {
                if let Some(i) = self.catalog.apps.iter().position(|a| a.id == app.id) {
                    self.launch(i);
                }
            }
            DockAction::Focus(w) => self.desk.activate(w),
            DockAction::Minimize(w) => self.desk.minimize(w),
            DockAction::Close(w) => self.desk.close(w),
            DockAction::Launcher => self.open_popup(Popup::Grid),
            DockAction::Menu { item, anchor } => {
                let entry = &self.dock.items()[item];
                let mut items = vec![MenuItem::new(entry.label()).disabled(), MenuItem::separator()];
                if entry.app.is_some() {
                    items.push(MenuItem::new("Nowe okno"));
                }
                items.push(MenuItem::new("Minimalizuj"));
                items.push(if entry.windows.is_empty() { MenuItem::new("Zamknij").disabled() } else { MenuItem::new("Zamknij") });
                let font = self.desk.theme.metrics.font;
                let menu = Menu::new(items, Rect::new(anchor.x, anchor.y - 4, anchor.w, 0), self.desk.screen, font);
                self.open_popup(Popup::Menu { menu, item });
            }
        }
    }

    fn menu_choice(&mut self, item: usize, label: &str) {
        let Some(entry) = self.dock.items().get(item).cloned() else { return };
        match label {
            "Nowe okno" => {
                if let Some(app) = entry.app {
                    self.dock_action(DockAction::Launch(app));
                }
            }
            "Minimalizuj" => entry.windows.iter().for_each(|&w| self.desk.minimize(w)),
            "Zamknij" => entry.windows.iter().for_each(|&w| self.desk.close(w)),
            _ => {}
        }
    }

    fn panel_action(&mut self, action: PanelAction) {
        match action {
            PanelAction::Launcher(_) => self.open_popup(Popup::Grid),
            PanelAction::Workspace(n) => self.desk.workspace(n),
            PanelAction::Clock(_) => {
                let today = date_text(&DateTime::now(UTC_OFFSET_MIN));
                self.notify("Dzisiaj", &today, Icon::Clock);
            }
            PanelAction::Tray { id: TRAY_SETTINGS, .. } => self.open_popup(Popup::Settings),
            PanelAction::Tray { id: TRAY_POWER, anchor } => {
                let items = vec![MenuItem::new("Uruchom ponownie"), MenuItem::new("Wyłącz komputer")];
                let font = self.desk.theme.metrics.font;
                let menu = Menu::new(items, anchor, self.desk.screen, font);
                self.open_popup(Popup::Menu { menu, item: usize::MAX });
            }
            PanelAction::Tray { .. } => {}
        }
    }

    fn power(&mut self, label: &str) {
        let command = if label == "Wyłącz komputer" { "poweroff" } else { "reboot" };
        if rt::fs::write("sys:/power", command.as_bytes()).is_err() {
            self.notify("Zasilanie", "Brak dostępu do sys:/power", Icon::Power);
        }
    }

    fn settings_rect(&self) -> Rect {
        let s = self.desk.screen;
        Rect::new(s.right() - 340, PANEL_HEIGHT + 10, 328, 300)
    }

    fn apply_settings(&mut self) {
        let base = if self.settings.dark { Theme::dark() } else { Theme::light() };
        let mut theme = base.with_accent(self.desk.theme.palette.accent);
        theme.animations = self.settings.animations;
        theme.metrics.radius = self.settings.radius;
        self.desk.set_theme(theme);
        self.dirty = true;
    }

    fn frame(&mut self, now: u64) {
        let status = self.status();
        let minute = status.time.as_ref().map_or(0, |t| t.minute);
        if minute != self.minute {
            self.minute = minute;
            self.dirty = true;
        }
        if self.toasts.expire(now) {
            self.dirty = true;
        }
        let input = core::mem::take(&mut self.input);
        match &mut self.popup {
            Popup::None => {
                if let Some(a) = self.panel.handle(&input, &status) {
                    self.panel_action(a);
                } else if let Some(a) = self.dock.handle(&input, now) {
                    self.dock_action(a);
                }
            }
            Popup::Menu { menu, item } => match menu.handle(&input) {
                MenuResult::Chosen(i) => {
                    let (label, item) = (menu.items[i].label.clone(), *item);
                    self.close_popup();
                    if item == usize::MAX { self.power(&label) } else { self.menu_choice(item, &label) }
                }
                MenuResult::Dismissed => self.close_popup(),
                MenuResult::None => {}
            },
            _ => {}
        }
        let animating = self.dock.animating(now);
        if !(self.dirty || animating || input.active() || input.inside) {
            self.input = input;
            self.input.end_frame();
            return;
        }
        self.dirty = false;
        self.redraw(&input, &status, now);
        self.input = input;
        self.input.end_frame();
    }

    fn redraw(&mut self, input: &Input, status: &Status, now: u64) {
        let screen = self.desk.screen;
        let theme = self.desk.theme.clone();
        for r in core::mem::take(&mut self.drawn) {
            self.desk.clear(r);
        }
        let mut drawn = vec![self.panel.rect(), self.dock.bounds(now)];
        let toasts = self.toasts.area(screen, PANEL_HEIGHT);
        if !self.toasts.list.is_empty() {
            drawn.push(toasts.outset(30));
        }
        let settings_area = self.settings_rect();
        let mut canvas = self.desk.overlay();
        self.panel.draw(&mut canvas, &theme, input, status);
        self.dock.draw(&mut canvas, &theme, now);
        self.toasts.draw(&mut canvas, &theme, screen, PANEL_HEIGHT);
        let mut close = false;
        let mut launch = None;
        let mut settings_changed = false;
        let popup_rect = match &self.popup {
            Popup::Grid => Some(screen),
            Popup::Menu { menu, .. } => Some(menu.rect.outset(30)),
            Popup::Settings => Some(settings_area.outset(30)),
            Popup::None => None,
        };
        {
            let mut ui = Ui::new(&mut canvas, &theme, input, &mut self.ui);
            match &mut self.popup {
                Popup::Grid => match self.grid.show(&mut ui, screen, &self.catalog.apps) {
                    GridResult::Launch(i) => launch = Some(i),
                    GridResult::Close => close = true,
                    GridResult::None => {}
                },
                Popup::Menu { menu, .. } => menu.draw(&mut ui),
                Popup::Settings => {
                    if input.pressed && !settings_area.contains(input.x, input.y) && !self.panel.rect().contains(input.x, input.y) {
                        close = true;
                    }
                    settings_changed = settings_ui(&mut ui, settings_area, &mut self.settings, self.wallpapers.len(), &mut close);
                }
                Popup::None => {}
            }
            ui.finish();
        }
        let cursor = self.ui.cursor().max(self.panel.cursor());
        drop(canvas);
        if let Some(r) = popup_rect {
            drawn.push(r);
        }
        for r in drawn.iter() {
            self.desk.damage(*r);
        }
        self.drawn = drawn;
        self.desk.set_cursor(cursor);
        self.desk.present();
        if settings_changed {
            self.apply_settings();
        }
        if let Some(i) = launch {
            self.close_popup();
            self.launch(i);
        } else if close {
            self.close_popup();
        }
    }

    fn next_wake(&self, now: u64) -> u64 {
        let mut wake = now + IDLE_MS;
        if let Some(t) = self.dock.next_wake(now) {
            wake = wake.min(t);
        }
        if let Some(t) = self.toasts.next_wake(now) {
            wake = wake.min(t);
        }
        wake
    }
}

fn settings_ui(ui: &mut Ui, area: Rect, s: &mut Settings, wallpapers: usize, close: &mut bool) -> bool {
    ui.glass(area, ui.theme.metrics.radius);
    let mut col = Column::new(area.inset(18), 10);
    ui.heading(col.next(26), "Ustawienia pulpitu");
    let before = (s.dark, s.animations, s.radius, s.wallpaper);
    ui.switch(col.next(32), "Tryb ciemny", &mut s.dark);
    ui.switch(col.next(32), "Animacje okien", &mut s.animations);
    ui.dim(col.next(18), &format!("Zaokrąglenie rogów: {} px", s.radius));
    ui.slider(id("settings.radius"), col.next(24), &mut s.radius, 0, 24);
    col.skip(6);
    if ui.button(col.next(34), "Następna tapeta") {
        s.wallpaper = (s.wallpaper + 1) % wallpapers.max(1);
    }
    if ui.primary(col.next(34), "Gotowe") {
        *close = true;
    }
    before != (s.dark, s.animations, s.radius, s.wallpaper)
}

fn main() {
    vise::text::install(REGULAR, MEDIUM, BOLD);
    let theme = Theme::load(THEME_PATH);
    let Some(desk) = Desktop::start(theme) else {
        println!("sysdemo: kompozytor odmówił (czy działa już inna powłoka?)");
        return;
    };
    let mut shell = Shell::new(desk);
    shell.notify("Witaj", "Pulpit zbudowany z bibliotek sys/", Icon::Home);
    let mut applied = shell.settings.wallpaper;
    loop {
        let now = now_ms();
        let wait = shell.next_wake(now).saturating_sub(now).max(1);
        for event in shell.desk.wait(wait) {
            shell.handle_event(&event);
        }
        for (_, code) in shell.launcher.reap() {
            if code != 0 {
                shell.notify("Program zakończony", &format!("kod wyjścia {code}"), Icon::Info);
            }
        }
        shell.frame(now_ms());
        if shell.settings.wallpaper != applied {
            applied = shell.settings.wallpaper;
            shell.apply_wallpaper();
        }
    }
}
