use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::time::{DateTime, now_ns};
use vise::{Canvas, Color, Image, Rect};
use wire::{Conn, Decor, Event, State, Surface};

use crate::apps::{Action, App, AppKind, Ctx, Pointer, Power, Stats};
use crate::config::{Bind, Config, Prefs, SETTINGS_PATH};
use crate::input::{self, Key, KeyEvent};
use crate::shell::{self, Dock, DockItem, Launcher, Menu, MenuCmd, MenuCtx, Osd, Panel, PanelHit, PanelState, WORKSPACES};
use crate::storage::Storage;
use crate::theme::PALETTES;
use crate::wallpaper;

const FRAME_MS: u64 = 16;
const SAVE_DELAY_MS: u64 = 1200;
const POWER_MS: u64 = 700;
const LOCK_MS: u64 = 260;
const TITLE_H: i32 = 38;
const IDLE_MS: u64 = 60_000;
const DEFAULT_MENUS: &[&str] = &["Plik", "Widok", "Przejdź"];

pub struct Env {
    pub prefs: Prefs,
    pub storage: Storage,
}

impl Env {
    fn ctx(&self, now: u64, focused: bool, tiling: bool, stats: Stats) -> Ctx<'_> {
        Ctx { theme: &self.prefs.theme, now, focused, storage: &self.storage, prefs: &self.prefs, stats, tiling, actions: Vec::new() }
    }
}

struct Shutdown {
    power: Power,
    since: u64,
    sent: bool,
}

struct Lock {
    since: u64,
    leaving: Option<u64>,
}

impl Lock {
    fn alpha(&self, now: u64) -> u8 {
        let p = match self.leaving {
            Some(t) => 1024 - vise::anim::progress(t, now, LOCK_MS),
            None => vise::anim::ease_out_cubic(vise::anim::progress(self.since, now, LOCK_MS)),
        };
        (p * 255 / 1024) as u8
    }

    fn animating(&self, now: u64) -> bool {
        self.leaving.is_some() || now < self.since + LOCK_MS
    }
}

struct AppWin {
    app: Box<dyn App>,
    surface: Surface,
    title: String,
    focused: bool,
    configured: bool,
    dirty: bool,
}

pub struct Desk {
    conn: Conn,
    screen: Rect,
    wallpaper: Image,
    backdrop: Image,
    background: Surface,
    overlay: Surface,
    env: Env,
    binds: Vec<Bind>,
    dock: Dock,
    dock_apps: Vec<AppKind>,
    windows: BTreeMap<u64, AppWin>,
    ticks: BTreeMap<u64, u64>,
    state: State,
    foreign_title: Option<String>,
    save_at: Option<u64>,
    shutdown: Option<Shutdown>,
    panel_hover: Option<PanelHit>,
    dock_hover: Option<DockItem>,
    menu: Option<Menu>,
    launcher: Option<Launcher>,
    lock: Option<Lock>,
    osd: Option<Osd>,
    pointer: (i32, i32),
    cursor: u64,
    grab: u64,
    damage: Vec<Rect>,
    panel_sig: String,
    dock_sig: String,
    overlay_sig: String,
    minute: u64,
    stats: Stats,
}

impl Desk {
    pub fn new(conn: Conn, storage: Storage, cfg: Config, now: u64) -> Option<Self> {
        let (w, h) = (conn.width as i32, conn.height as i32);
        let screen = Rect::new(0, 0, w, h);
        let prefs = cfg.prefs.clone();
        let theme = prefs.theme;
        let wallpaper = wallpaper::generate(theme.palette, w, h, prefs.stars);
        let backdrop = vise::blur::frosted(&wallpaper, theme.blur);
        let background = conn.create(wire::ROLE_BACKGROUND, w, h, (w, h))?;
        let overlay = conn.create(wire::ROLE_OVERLAY, w, h, (w, h))?;
        let mut desk = Desk {
            conn,
            screen,
            wallpaper,
            backdrop,
            background,
            overlay,
            dock: Dock::layout(screen, &cfg.dock, prefs.dock_icon),
            dock_apps: cfg.dock.clone(),
            env: Env { prefs, storage },
            binds: cfg.binds.clone(),
            windows: BTreeMap::new(),
            ticks: BTreeMap::new(),
            state: State::default(),
            foreign_title: None,
            save_at: None,
            shutdown: None,
            panel_hover: None,
            dock_hover: None,
            menu: None,
            launcher: None,
            lock: None,
            osd: None,
            pointer: (-1, -1),
            cursor: wire::CURSOR_ARROW,
            grab: 0,
            damage: vec![screen],
            panel_sig: String::new(),
            dock_sig: String::new(),
            overlay_sig: String::new(),
            minute: 0,
            stats: Stats { frame_us: 0, windows: 0, width: w, height: h },
        };
        desk.paint_background();
        desk.configure_compositor(now);
        desk.register_binds();
        for kind in cfg.autostart.iter() {
            desk.open(*kind, now);
        }
        if let Some(e) = cfg.errors.first() {
            desk.notify(format!("Błąd konfiguracji: {e}"), now);
        }
        Some(desk)
    }

    fn work_area(screen: Rect, dock: &Dock, gap: i32) -> Rect {
        let g = gap.max(4);
        Rect::new(screen.x + g, shell::PANEL_H + g, dock.rect.x - g - screen.x - g, screen.h - shell::PANEL_H - 2 * g)
    }

    fn decor(&self) -> Decor {
        let p = &self.env.prefs;
        let t = p.theme;
        let pal = t.palette;
        let idle = if pal.dark { Color::WHITE.with_alpha(46) } else { pal.text_faint.with_alpha(90) };
        let mut flags = 0;
        if p.shadows {
            flags |= wire::DECOR_SHADOWS;
        }
        if p.animations {
            flags |= wire::DECOR_ANIMATIONS;
        }
        if p.buttons_right {
            flags |= wire::DECOR_BUTTONS_RIGHT;
        }
        Decor {
            glass: t.window_glass().0,
            surface: pal.surface.0,
            border: pal.border.0,
            text: pal.text.0,
            text_dim: pal.text_dim.0,
            shadow: pal.shadow.0,
            close: pal.close.0,
            minimize: pal.minimize.0,
            maximize: pal.maximize.0,
            accent: t.accent.0,
            idle: idle.0,
            radius: t.radius.clamp(0, 255) as u8,
            blur: t.blur.clamp(0, 255) as u8,
            flags,
        }
    }

    fn configure_compositor(&mut self, now: u64) {
        let p = &self.env.prefs;
        self.conn.decor(&self.decor());
        self.conn.input(p.polish_layout, p.repeat_delay, p.repeat_rate, p.pointer_speed, p.natural_scroll, p.double_click);
        let a = Self::work_area(self.screen, &self.dock, p.theme.gaps);
        self.conn.area(a.x, a.y, a.w, a.h, p.theme.gaps);
        if self.state.tiling != p.tiling || now == 0 {
            self.conn.wm(wire::WM_TILING, 0, if p.tiling { wire::TILING_ON } else { wire::TILING_OFF });
        }
    }

    fn register_binds(&self) {
        self.conn.bind(wire::BIND_CLEAR, 0, 0);
        for (i, b) in self.binds.iter().enumerate() {
            if let Some(usage) = input::usage_of(&b.key) {
                self.conn.bind(i as u64, b.mods, usage);
            }
        }
    }

    fn paint_background(&mut self) {
        let (w, h) = (self.screen.w as usize, self.screen.h as usize);
        let stride = self.background.stride;
        let buf = self.background.buffer();
        for y in 0..h {
            buf[y * stride..y * stride + w].copy_from_slice(&self.wallpaper.pixels[y * w..y * w + w]);
        }
        self.conn.commit(&self.background, 0, 0, w as i32, h as i32);
        self.damage_all();
    }

    fn damage(&mut self, r: Rect) {
        let r = r.intersect(&self.screen);
        if !r.is_empty() {
            self.damage.push(r);
        }
    }

    fn damage_all(&mut self) {
        self.damage.push(self.screen);
    }

    fn notify(&mut self, text: String, now: u64) {
        if let Some(o) = &self.osd {
            let r = o.rect(self.screen).outset(40);
            self.damage(r);
        }
        let since = if self.osd.is_some() { now.saturating_sub(200) } else { now };
        self.osd = Some(Osd { text, until: now + shell::OSD_MS, since });
    }

    fn open(&mut self, kind: AppKind, now: u64) {
        let app = {
            let ctx = self.env.ctx(now, true, self.state.tiling, self.stats);
            kind.create(&ctx)
        };
        self.open_app(app);
    }

    fn open_app(&mut self, app: Box<dyn App>) {
        let (w, h) = app.default_size();
        let (mw, mh) = app.min_size();
        let Some(surface) = self.conn.create(wire::ROLE_TOPLEVEL, w, (h - TITLE_H).max(1), (mw, (mh - TITLE_H).max(1))) else {
            return;
        };
        let title = app.title();
        self.conn.set_title(&surface, &title);
        self.windows.insert(surface.id, AppWin { app, surface, title, focused: false, configured: false, dirty: true });
        self.close_overlays();
    }

    fn close_window(&mut self, id: u64) {
        if let Some(w) = self.windows.remove(&id) {
            self.ticks.remove(&id);
            self.conn.destroy(w.surface);
        }
    }

    fn close_overlays(&mut self) {
        if self.menu.is_some() || self.launcher.is_some() {
            self.damage_all();
        }
        self.menu = None;
        self.launcher = None;
    }

    fn regenerate_wallpaper(&mut self) {
        let (w, h) = (self.screen.w, self.screen.h);
        self.wallpaper = wallpaper::generate(self.env.prefs.theme.palette, w, h, self.env.prefs.stars);
        self.backdrop = vise::blur::frosted(&self.wallpaper, self.env.prefs.theme.blur);
        self.paint_background();
    }

    fn set_theme(&mut self, i: usize, now: u64) {
        let p = PALETTES[i % PALETTES.len()];
        let mut prefs = self.env.prefs.clone();
        prefs.theme.palette = p;
        prefs.theme.accent = p.accent;
        self.set_prefs(prefs, now);
        self.notify(format!("Motyw: {}", p.name), now);
    }

    fn set_tiling(&mut self, on: bool, now: u64) {
        self.conn.wm(wire::WM_TILING, 0, if on { wire::TILING_ON } else { wire::TILING_OFF });
        if self.env.prefs.tiling != on {
            self.env.prefs.tiling = on;
            self.save_at = Some(now + SAVE_DELAY_MS);
        }
        self.notify(String::from(if on { "Kafelkowanie włączone" } else { "Okna pływające" }), now);
    }

    fn set_prefs(&mut self, prefs: Prefs, now: u64) {
        if prefs == self.env.prefs {
            return;
        }
        let old = core::mem::replace(&mut self.env.prefs, prefs.clone());
        if old.theme.palette.id != prefs.theme.palette.id || old.stars != prefs.stars {
            self.regenerate_wallpaper();
        } else if old.theme.blur != prefs.theme.blur {
            self.backdrop = vise::blur::frosted(&self.wallpaper, prefs.theme.blur);
        }
        if old.dock_icon != prefs.dock_icon {
            self.dock = Dock::layout(self.screen, &self.dock_apps, prefs.dock_icon);
        }
        if old.hostname != prefs.hostname {
            let _ = rt::fs::write("sys:hostname", format!("{}\n", prefs.hostname).as_bytes());
        }
        self.configure_compositor(now);
        if old.tiling != prefs.tiling {
            self.conn.wm(wire::WM_TILING, 0, if prefs.tiling { wire::TILING_ON } else { wire::TILING_OFF });
        }
        for w in self.windows.values_mut() {
            w.dirty = true;
        }
        self.save_at = Some(now + SAVE_DELAY_MS);
        self.damage_all();
    }

    fn save_prefs(&mut self, now: u64) {
        self.save_at = None;
        if let Err(e) = self.env.storage.write(SETTINGS_PATH, self.env.prefs.to_lua().as_bytes()) {
            self.notify(format!("Nie zapisano ustawień: {}", e.message()), now);
        }
    }

    fn power(&mut self, power: Power, now: u64) {
        if self.shutdown.is_none() {
            self.close_overlays();
            self.shutdown = Some(Shutdown { power, since: now, sent: false });
            self.damage_all();
        }
    }

    fn finish_power(&mut self, now: u64) {
        let Some(s) = &mut self.shutdown else { return };
        if s.sent || now < s.since + POWER_MS {
            return;
        }
        s.sent = true;
        let cmd = if s.power == Power::Off { "poweroff" } else { "reboot" };
        if self.save_at.is_some() {
            self.save_prefs(now);
        }
        if let Err(e) = rt::fs::write("sys:power", cmd.as_bytes()) {
            self.shutdown = None;
            self.notify(format!("Nie można wyłączyć systemu: {}", e.message()), now);
            self.damage_all();
        }
    }

    fn apply(&mut self, actions: Vec<Action>, source: Option<u64>, now: u64) {
        for a in actions {
            match a {
                Action::Open(kind) => self.open(kind, now),
                Action::OpenFile(path) => {
                    let app = {
                        let ctx = self.env.ctx(now, true, self.state.tiling, self.stats);
                        Box::new(crate::apps::notes::Notes::new(Some(&path), &ctx))
                    };
                    self.open_app(app);
                }
                Action::SetTheme(i) => self.set_theme(i, now),
                Action::SetAccent(c) => {
                    let mut prefs = self.env.prefs.clone();
                    prefs.theme.accent = c;
                    self.set_prefs(prefs, now);
                }
                Action::SetTiling(on) => self.set_tiling(on, now),
                Action::Prefs(p) => self.set_prefs(*p, now),
                Action::Power(p) => self.power(p, now),
                Action::CloseSelf => {
                    if let Some(id) = source {
                        self.close_window(id);
                    }
                }
                Action::Lock => self.lock(now),
                Action::Notify(s) => self.notify(s, now),
            }
        }
    }

    fn lock(&mut self, now: u64) {
        if self.lock.is_none() {
            self.close_overlays();
            self.lock = Some(Lock { since: now, leaving: None });
        }
    }

    fn unlock(&mut self, now: u64) {
        if let Some(l) = &mut self.lock
            && l.leaving.is_none()
            && now >= l.since + LOCK_MS / 2
        {
            l.leaving = Some(now);
        }
    }

    fn with_app<R>(&mut self, id: u64, now: u64, f: impl FnOnce(&mut dyn App, Rect, &mut Ctx) -> R) -> Option<R> {
        let tiling = self.state.tiling;
        let stats = self.stats;
        let env = &self.env;
        let w = self.windows.get_mut(&id)?;
        let mut ctx = env.ctx(now, w.focused, tiling, stats);
        let area = Rect::new(0, 0, w.surface.w, w.surface.h);
        let r = f(w.app.as_mut(), area, &mut ctx);
        let actions = core::mem::take(&mut ctx.actions);
        drop(ctx);
        self.apply(actions, Some(id), now);
        Some(r)
    }

    fn mark(&mut self, id: u64, changed: Option<bool>) {
        if changed == Some(true)
            && let Some(w) = self.windows.get_mut(&id)
        {
            w.dirty = true;
        }
    }

    pub fn wait(&self, timeout_ms: u64) -> Vec<Event> {
        self.conn.wait(timeout_ms)
    }

    pub fn handle(&mut self, events: Vec<Event>, now: u64) {
        for ev in events {
            match ev {
                Event::Configure { surface, w, h, flags } => {
                    if let Some(win) = self.windows.get_mut(&surface) {
                        win.surface.resize(w, h);
                        win.focused = flags & wire::CONF_FOCUSED != 0;
                        win.configured = true;
                        win.dirty = true;
                    }
                }
                Event::Pointer { surface, ev } if surface == self.overlay.id => self.overlay_pointer(ev, now),
                Event::Pointer { surface, ev } => {
                    let p = match ev {
                        wire::Pointer::Move { x, y, held } => Pointer::Move { x, y, held },
                        wire::Pointer::Down { x, y, button, double } => Pointer::Down { x, y, button, double },
                        wire::Pointer::Up { x, y } => Pointer::Up { x, y },
                        wire::Pointer::Scroll { x, y, dy } => Pointer::Scroll { x, y, dy },
                        wire::Pointer::Leave => Pointer::Leave,
                    };
                    let r = self.with_app(surface, now, |app, area, ctx| app.pointer(p, area, ctx));
                    self.mark(surface, r);
                }
                Event::Key { surface, key } => {
                    let ev = input::from_wire(&key);
                    if surface == self.overlay.id {
                        self.overlay_key(&ev, now);
                    } else {
                        let r = self.with_app(surface, now, |app, _, ctx| app.key(&ev, ctx));
                        self.mark(surface, r);
                    }
                }
                Event::Close { surface } => self.close_window(surface),
                Event::State(s) => self.set_state(s, now),
                Event::Bind(i) => {
                    if let Some(b) = self.binds.get(i as usize).cloned() {
                        self.run_bind(&b.action, now);
                    }
                }
                Event::Super => {
                    if self.lock.is_none() && self.shutdown.is_none() {
                        self.toggle_launcher();
                    }
                }
            }
        }
    }

    fn set_state(&mut self, s: State, now: u64) {
        let old = self.state;
        self.state = s;
        if old.workspace != s.workspace && old.focused != u64::MAX && old != State::default() {
            self.notify(format!("Obszar roboczy {}", s.workspace + 1), now);
        }
        if old.focused != s.focused {
            self.foreign_title = if s.focused != 0 && !self.windows.contains_key(&s.focused) { self.conn.title_of(s.focused) } else { None };
        }
        self.stats.windows = s.windows;
    }

    fn run_bind(&mut self, action: &str, now: u64) {
        let mut parts = action.split_whitespace();
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("");
        let dir = match arg {
            "left" => Some(wire::DIR_LEFT),
            "right" => Some(wire::DIR_RIGHT),
            "up" => Some(wire::DIR_UP),
            "down" => Some(wire::DIR_DOWN),
            _ => None,
        };
        let num = arg.parse::<usize>().ok().filter(|n| (1..=WORKSPACES).contains(n)).map(|n| n - 1);
        match cmd {
            "spawn" => {
                if let Some(k) = AppKind::from_id(arg) {
                    self.open(k, now);
                }
            }
            "launcher" => self.toggle_launcher(),
            "close" => self.conn.wm(wire::WM_CLOSE, 0, 0),
            "toggle-tiling" => {
                let on = !self.state.tiling;
                self.set_tiling(on, now);
            }
            "toggle-floating" => self.conn.wm(wire::WM_FLOAT, 0, 0),
            "maximize" => self.conn.wm(wire::WM_MAXIMIZE, 0, 0),
            "toggle-orientation" => self.conn.wm(wire::WM_ORIENT, 0, 0),
            "cycle" => self.conn.wm(wire::WM_CYCLE, 0, 0),
            "lock" => self.lock(now),
            "next-theme" => {
                let i = self.env.prefs.theme.index() + 1;
                self.set_theme(i, now);
            }
            "focus" => {
                if let Some(d) = dir {
                    self.conn.wm(wire::WM_FOCUS_DIR, 0, d);
                }
            }
            "move" => {
                if let Some(d) = dir {
                    self.conn.wm(wire::WM_SNAP, 0, d);
                }
            }
            "workspace" => {
                if let Some(n) = num {
                    self.conn.wm(wire::WM_WORKSPACE, 0, n as u64);
                }
            }
            "send" => {
                if let Some(n) = num
                    && self.state.focused != 0
                {
                    self.conn.wm(wire::WM_SEND, 0, n as u64);
                    self.notify(format!("Okno przeniesione na obszar {}", n + 1), now);
                }
            }
            _ => self.notify(format!("Nieznana akcja: {action}"), now),
        }
    }

    fn toggle_launcher(&mut self) {
        self.menu = None;
        self.launcher = match self.launcher {
            Some(_) => None,
            None => Some(Launcher::new()),
        };
        self.damage_all();
    }

    fn overlay_key(&mut self, ev: &KeyEvent, now: u64) {
        if self.shutdown.is_some() || !ev.pressed {
            return;
        }
        if self.lock.is_some() {
            if matches!(ev.key, Key::Enter | Key::Space | Key::Escape) {
                self.unlock(now);
            }
            return;
        }
        if let Some(l) = &mut self.launcher {
            match ev.key {
                Key::Escape => self.launcher = None,
                Key::Enter => {
                    let pick = l.results().get(l.selected).copied();
                    self.launcher = None;
                    if let Some(k) = pick {
                        self.open(k, now);
                    }
                }
                Key::Left => l.move_sel(-1, 0),
                Key::Right => l.move_sel(1, 0),
                Key::Up => l.move_sel(0, -1),
                Key::Down => l.move_sel(0, 1),
                Key::Tab => l.move_sel(1, 0),
                _ => {
                    if l.field.key(ev) {
                        l.selected = 0;
                    }
                }
            }
            self.damage_all();
            return;
        }
        if let Some(m) = &mut self.menu {
            let selectable: Vec<usize> = m.items.iter().enumerate().filter(|(_, i)| i.cmd.is_some()).map(|(i, _)| i).collect();
            let pos = m.hover.and_then(|h| selectable.iter().position(|s| *s == h));
            match ev.key {
                Key::Escape => self.menu = None,
                Key::Down if !selectable.is_empty() => m.hover = Some(selectable[pos.map(|p| (p + 1) % selectable.len()).unwrap_or(0)]),
                Key::Up if !selectable.is_empty() => {
                    m.hover = Some(selectable[pos.map(|p| (p + selectable.len() - 1) % selectable.len()).unwrap_or(selectable.len() - 1)])
                }
                Key::Enter => {
                    let cmd = m.hover.and_then(|h| m.items[h].cmd);
                    self.menu = None;
                    if let Some(c) = cmd {
                        self.menu_cmd(c, now);
                    }
                }
                _ => {}
            }
            self.damage_all();
        }
    }

    fn focused_kind(&self) -> Option<AppKind> {
        self.windows.get(&self.state.focused).map(|w| w.app.kind())
    }

    fn menu_cmd(&mut self, cmd: MenuCmd, now: u64) {
        match cmd {
            MenuCmd::Open(k) => self.open(k, now),
            MenuCmd::NewWindow => {
                if let Some(k) = self.focused_kind() {
                    self.open(k, now);
                }
            }
            MenuCmd::Close => self.conn.wm(wire::WM_CLOSE, 0, 0),
            MenuCmd::Minimize => self.conn.wm(wire::WM_MINIMIZE, 0, 0),
            MenuCmd::Maximize => self.conn.wm(wire::WM_MAXIMIZE, 0, 0),
            MenuCmd::ToggleFloating => self.conn.wm(wire::WM_FLOAT, 0, 0),
            MenuCmd::ToggleTiling => self.run_bind("toggle-tiling", now),
            MenuCmd::Orientation => self.conn.wm(wire::WM_ORIENT, 0, 0),
            MenuCmd::NextTheme => self.run_bind("next-theme", now),
            MenuCmd::Workspace(n) => self.conn.wm(wire::WM_WORKSPACE, 0, n as u64),
            MenuCmd::SendTo(n) => self.conn.wm(wire::WM_SEND, 0, n as u64),
            MenuCmd::Launcher => self.toggle_launcher(),
            MenuCmd::Lock => self.lock(now),
            MenuCmd::Power(p) => self.power(p, now),
        }
    }

    fn panel_state_parts(&self) -> (String, &'static [&'static str]) {
        if let Some(w) = self.windows.get(&self.state.focused) {
            return (String::from(w.app.kind().name()), w.app.menus());
        }
        match &self.foreign_title {
            Some(t) if self.state.focused != 0 => (t.clone(), DEFAULT_MENUS),
            _ => (String::from("Kosix"), DEFAULT_MENUS),
        }
    }

    fn clock(&self) -> String {
        let p = &self.env.prefs;
        shell::clock_label(&DateTime::now(p.timezone), p.clock_seconds, p.clock_date)
    }

    fn occupied(&self) -> [bool; WORKSPACES] {
        core::array::from_fn(|i| self.state.occupied & (1 << i) != 0)
    }

    fn panel(&self, app: &str, menus: &'static [&'static str], clock: &str) -> Panel {
        let st = PanelState {
            app,
            menus,
            workspace: self.state.workspace,
            occupied: self.occupied(),
            tiling: self.state.tiling,
            clock,
            open_menu: self.menu.as_ref().map(|m| m.hit),
            layout: "PL",
        };
        Panel::layout(self.screen, &st)
    }

    fn panel_hit(&self, x: i32, y: i32) -> Option<PanelHit> {
        let (app, menus) = self.panel_state_parts();
        self.panel(&app, menus, &self.clock()).hit(x, y)
    }

    fn open_menu(&mut self, hit: PanelHit) {
        let (app, menus) = self.panel_state_parts();
        let panel = self.panel(&app, menus, &self.clock());
        let name = match hit {
            PanelHit::Menu(i) => menus.get(i).copied().unwrap_or(""),
            _ => "",
        };
        let mctx = MenuCtx {
            app: self.focused_kind(),
            has_window: self.state.focused != 0,
            tiling: self.state.tiling,
            floating: self.state.floating,
            workspace: self.state.workspace,
        };
        let items = shell::menu_items(hit, name, &mctx);
        self.menu = if items.is_empty() { None } else { Some(Menu::new(hit, panel.anchor(hit), items, self.screen)) };
        self.damage_all();
    }

    fn overlay_pointer(&mut self, ev: wire::Pointer, now: u64) {
        match ev {
            wire::Pointer::Move { x, y, .. } => {
                self.pointer = (x, y);
                self.hover(x, y);
            }
            wire::Pointer::Down { x, y, button: 0, .. } => {
                self.pointer = (x, y);
                self.press(x, y, now);
            }
            wire::Pointer::Scroll { x, y, dy } => {
                if self.lock.is_none()
                    && self.launcher.is_none()
                    && self.panel_hit(x, y).is_some_and(|h| matches!(h, PanelHit::Workspace(_)))
                {
                    let n = (self.state.workspace as i32 + dy.signum()).clamp(0, WORKSPACES as i32 - 1);
                    self.conn.wm(wire::WM_WORKSPACE, 0, n as u64);
                }
            }
            wire::Pointer::Leave => {
                self.pointer = (-1, -1);
                self.panel_hover = None;
                self.dock_hover = None;
                self.set_cursor(wire::CURSOR_ARROW);
            }
            _ => {}
        }
    }

    fn set_cursor(&mut self, shape: u64) {
        if shape != self.cursor {
            self.cursor = shape;
            self.conn.cursor(&self.overlay, shape);
        }
    }

    fn hover(&mut self, x: i32, y: i32) {
        if self.lock.is_some() || self.shutdown.is_some() {
            self.set_cursor(wire::CURSOR_ARROW);
            return;
        }
        if let Some(l) = &mut self.launcher {
            let h = l.item_at(Launcher::rect(self.screen), x, y);
            l.hover = h;
            self.set_cursor(if h.is_some() { wire::CURSOR_HAND } else { wire::CURSOR_ARROW });
            return;
        }
        let panel_hit = self.panel_hit(x, y);
        if let Some(m) = &mut self.menu {
            m.hover = m.item_at(x, y);
            if let Some(h @ (PanelHit::Menu(_) | PanelHit::Logo)) = panel_hit
                && h != m.hit
            {
                self.open_menu(h);
            }
        }
        self.panel_hover = panel_hit;
        self.dock_hover = if self.menu.is_none() { self.dock.item_at(x, y).map(|d| d.0) } else { None };
        let hand = self.dock_hover.is_some() || panel_hit.is_some() || self.menu.as_ref().is_some_and(|m| m.hover.is_some());
        self.set_cursor(if hand { wire::CURSOR_HAND } else { wire::CURSOR_ARROW });
    }

    fn press(&mut self, x: i32, y: i32, now: u64) {
        if self.shutdown.is_some() {
            return;
        }
        if self.lock.is_some() {
            self.unlock(now);
            return;
        }
        if let Some(l) = &self.launcher {
            let r = Launcher::rect(self.screen);
            if let Some(i) = l.item_at(r, x, y) {
                let k = l.results().get(i).copied();
                self.launcher = None;
                if let Some(k) = k {
                    self.open(k, now);
                }
            } else if !r.contains(x, y) {
                self.launcher = None;
            }
            self.damage_all();
            return;
        }
        let panel_hit = self.panel_hit(x, y);
        if let Some(m) = &self.menu {
            let hit_menu = m.hit;
            let cmd = m.item_at(x, y).and_then(|i| m.items[i].cmd);
            let inside = m.rect.contains(x, y);
            if let Some(c) = cmd {
                self.menu = None;
                self.damage_all();
                self.menu_cmd(c, now);
                return;
            }
            if inside {
                return;
            }
            self.menu = None;
            self.damage_all();
            if panel_hit == Some(hit_menu) {
                return;
            }
        }
        if let Some(h) = panel_hit {
            match h {
                PanelHit::Logo | PanelHit::Menu(_) => self.open_menu(h),
                PanelHit::Workspace(i) => self.conn.wm(wire::WM_WORKSPACE, 0, i as u64),
                PanelHit::Tiling => self.run_bind("toggle-tiling", now),
                PanelHit::Clock => {
                    let d = DateTime::now(self.env.prefs.timezone);
                    self.notify(format!("{} {}", shell::long_date(&d), d.year), now);
                }
            }
            return;
        }
        if let Some((item, _)) = self.dock.item_at(x, y) {
            match item {
                DockItem::App(kind) => self.dock_app(kind, now),
                DockItem::Launcher => self.toggle_launcher(),
                DockItem::Lock => self.lock(now),
            }
        }
    }

    fn dock_app(&mut self, kind: AppKind, now: u64) {
        let ids: Vec<u64> = self.windows.iter().filter(|(_, w)| w.app.kind() == kind).map(|(id, _)| *id).collect();
        if ids.is_empty() {
            self.open(kind, now);
            return;
        }
        let next = match ids.iter().position(|id| *id == self.state.focused) {
            Some(i) => ids[(i + 1) % ids.len()],
            None => ids[0],
        };
        self.conn.wm(wire::WM_RESTORE, next, 0);
    }

    fn running(&self) -> Vec<(AppKind, bool)> {
        let mut v: Vec<(AppKind, bool)> = Vec::new();
        for (id, w) in self.windows.iter() {
            let f = *id == self.state.focused;
            match v.iter_mut().find(|e| e.0 == w.app.kind()) {
                Some(e) => e.1 |= f,
                None => v.push((w.app.kind(), f)),
            }
        }
        v.sort();
        v
    }

    pub fn next_wake(&self, now: u64) -> u64 {
        if self.animating(now) {
            return now + FRAME_MS;
        }
        let period = if self.env.prefs.clock_seconds { 1000 } else { IDLE_MS };
        let mut t = (now / period + 1) * period;
        let mut at = |v: u64| t = t.min(v);
        if let Some(v) = self.save_at {
            at(v);
        }
        if let Some(s) = self.shutdown.as_ref().filter(|s| !s.sent) {
            at(s.since + POWER_MS);
        }
        for &v in self.ticks.values() {
            at(v);
        }
        if let Some(v) = term::pty::next_deadline(now) {
            at(v);
        }
        if let Some(o) = &self.osd {
            at(o.until.saturating_sub(260));
        }
        if self.launcher.is_some() {
            at((now / 530 + 1) * 530);
        }
        t.max(now)
    }

    fn animating(&self, now: u64) -> bool {
        self.lock.as_ref().is_some_and(|l| l.animating(now))
            || self.osd.as_ref().is_some_and(|o| now < o.since + 160 || now + 260 >= o.until)
            || self.shutdown.as_ref().is_some_and(|s| now < s.since + 300)
    }

    fn control(&mut self, line: &str, now: u64) {
        let (cmd, rest) = line.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((line, ""));
        let action = match cmd {
            "open" => match AppKind::from_id(rest) {
                Some(kind) => Some(Action::Open(kind)),
                None if !rest.is_empty() => Some(Action::OpenFile(String::from(rest))),
                None => None,
            },
            "theme" => crate::theme::Theme::by_id(rest).and_then(|p| PALETTES.iter().position(|q| q.id == p.id)).map(Action::SetTheme),
            "accent" => crate::config::parse_color(rest).map(Action::SetAccent),
            "tiling" => Some(Action::SetTiling(matches!(rest, "on" | "wł" | "1"))),
            "lock" => Some(Action::Lock),
            "notify" if !rest.is_empty() => Some(Action::Notify(String::from(rest))),
            "power" => Some(Action::Power(if rest == "reboot" { Power::Reboot } else { Power::Off })),
            _ => None,
        };
        match action {
            Some(a) => self.apply(vec![a], None, now),
            None => rt::println!("[loomde] nieznane polecenie sterujące: {line}"),
        }
    }

    fn poll_apps(&mut self, now: u64) {
        let active = term::pty::pump(now);
        for line in crate::ctl::pump() {
            self.control(&line, now);
        }
        if !active {
            return;
        }
        let ids: Vec<u64> = self.windows.keys().copied().collect();
        for id in ids {
            let r = self.with_app(id, now, |app, _, ctx| app.poll(ctx));
            self.mark(id, r);
        }
    }

    fn update(&mut self, now: u64) {
        self.poll_apps(now);
        if self.save_at.is_some_and(|t| now >= t) {
            self.save_prefs(now);
        }
        self.finish_power(now);
        let mut due = Vec::new();
        for (id, w) in self.windows.iter() {
            if let Some(iv) = w.app.tick_interval() {
                let next = *self.ticks.entry(*id).or_insert(now + iv);
                if now >= next {
                    due.push((*id, iv));
                }
            }
        }
        for (id, iv) in due {
            self.ticks.insert(id, now + iv);
            let r = self.with_app(id, now, |app, _, ctx| app.tick(ctx));
            self.mark(id, r);
        }
        if let Some(o) = &self.osd
            && now >= o.until
        {
            let r = o.rect(self.screen).outset(40);
            self.osd = None;
            self.damage(r);
        }
        if let Some(l) = &self.lock
            && l.leaving.is_some_and(|t| now >= t + LOCK_MS)
        {
            self.lock = None;
            self.damage_all();
        }
        let minute = rt::time::unix_ns() / 60_000_000_000;
        if minute != self.minute {
            self.minute = minute;
            if self.lock.is_some() {
                self.damage_all();
            }
        }
        let grab = if self.lock.is_some() || self.shutdown.is_some() {
            2
        } else if self.launcher.is_some() || self.menu.is_some() {
            1
        } else {
            0
        };
        if grab != self.grab {
            self.grab = grab;
            self.conn.grab(&self.overlay, grab);
        }
    }

    fn collect_damage(&mut self, now: u64) {
        let clock = self.clock();
        let (app, _) = self.panel_state_parts();
        let panel_sig = format!("{app}|{clock}|{:?}|{:?}|{:?}", self.state, self.panel_hover, self.menu.as_ref().map(|m| m.hit));
        if panel_sig != self.panel_sig {
            self.panel_sig = panel_sig;
            self.damage(Rect::new(0, 0, self.screen.w, shell::PANEL_H));
        }
        let running = self.running();
        let dock_sig = format!("{:?}|{:?}|{}", running, self.dock_hover, self.launcher.is_some());
        if dock_sig != self.dock_sig {
            self.dock_sig = dock_sig;
            let d = self.dock.rect;
            self.damage(Rect::new(d.x - 260, d.y - 30, d.w + 290, d.h + 60));
        }
        let overlay_sig = format!(
            "{:?}|{:?}|{:?}|{:?}",
            self.menu.as_ref().map(|m| (m.rect, m.hover)),
            self.launcher.as_ref().map(|l| (l.field.text.clone(), l.selected, l.hover, (now / 530) % 2)),
            self.osd.as_ref().map(|o| (o.text.clone(), o.since)),
            self.lock.as_ref().map(|l| l.alpha(now))
        );
        if overlay_sig != self.overlay_sig {
            self.overlay_sig = overlay_sig;
            if let Some(m) = &self.menu {
                let r = m.rect.outset(30);
                self.damage(r);
            }
            if self.launcher.is_some() || self.lock.is_some() {
                self.damage(Launcher::rect(self.screen).outset(40));
            }
        }
        if self.lock.as_ref().is_some_and(|l| l.animating(now)) || self.shutdown.as_ref().is_some_and(|s| now < s.since + 320) {
            self.damage_all();
        }
        if let Some(o) = &self.osd
            && (self.animating(now) || now + 300 >= o.until)
        {
            let r = o.rect(self.screen).outset(40);
            self.damage(r);
        }
    }

    fn draw_windows(&mut self, now: u64) {
        let tiling = self.state.tiling;
        let stats = self.stats;
        let mut actions = Vec::new();
        let mut titles = Vec::new();
        for (id, w) in self.windows.iter_mut() {
            if !w.configured || !w.dirty {
                continue;
            }
            w.dirty = false;
            let (sw, sh, stride) = (w.surface.w, w.surface.h, w.surface.stride);
            let area = Rect::new(0, 0, sw, sh);
            let mut ctx = self.env.ctx(now, w.focused, tiling, stats);
            {
                let buf = w.surface.buffer();
                let mut c = Canvas::new(&mut buf[..stride * sh as usize], stride as i32, sh).layer();
                c.clipped(area, |c| {
                    c.clear(area);
                    w.app.draw(c, area, &mut ctx);
                });
            }
            actions.push((*id, core::mem::take(&mut ctx.actions)));
            self.conn.commit(&w.surface, 0, 0, sw, sh);
            let title = w.app.title();
            if title != w.title {
                w.title = title.clone();
                titles.push((*id, title));
            }
        }
        for (id, title) in titles {
            if let Some(w) = self.windows.get(&id) {
                self.conn.set_title(&w.surface, &title);
            }
        }
        for (id, a) in actions {
            if !a.is_empty() {
                self.apply(a, Some(id), now);
            }
        }
    }

    fn merge(rects: &mut Vec<Rect>, screen: Rect) {
        let total: i64 = rects.iter().map(|r| r.area()).sum();
        if total > screen.area() * 6 / 10 {
            rects.clear();
            rects.push(screen);
            return;
        }
        let mut i = 0;
        while i < rects.len() {
            let mut merged = false;
            for j in i + 1..rects.len() {
                let u = rects[i].union(&rects[j]);
                if rects[i].intersects(&rects[j].outset(16)) || u.area() <= (rects[i].area() + rects[j].area()) * 5 / 4 {
                    rects[i] = u;
                    rects.remove(j);
                    merged = true;
                    break;
                }
            }
            if !merged {
                i += 1;
            }
        }
    }

    fn draw_overlay(&mut self, now: u64) {
        let mut dmg = core::mem::take(&mut self.damage);
        if dmg.is_empty() {
            return;
        }
        Self::merge(&mut dmg, self.screen);
        let t0 = now_ns();
        let clock = self.clock();
        let (app_name, menus) = self.panel_state_parts();
        let pstate = PanelState {
            app: &app_name,
            menus,
            workspace: self.state.workspace,
            occupied: self.occupied(),
            tiling: self.state.tiling,
            clock: &clock,
            open_menu: self.menu.as_ref().map(|m| m.hit),
            layout: "PL",
        };
        let panel = Panel::layout(self.screen, &pstate);
        let running = self.running();
        let date = DateTime::now(self.env.prefs.timezone);
        let lock_alpha = self.lock.as_ref().map(|l| l.alpha(now));
        let shutdown = self.shutdown.as_ref().map(|s| (s.power, (vise::anim::progress(s.since, now, 300) * 255 / 1024) as u8));
        let Desk { overlay, backdrop, env, dock, menu, launcher, osd, screen, panel_hover, dock_hover, .. } = self;
        let theme = env.prefs.theme;
        let (w, h) = (screen.w, screen.h);
        let buf = overlay.buffer();
        let mut c = Canvas::new(&mut buf[..(w * h) as usize], w, h).layer().with_backdrop(backdrop);
        for d in dmg.iter() {
            c.clipped(*d, |c| {
                c.clear(*d);
                if lock_alpha != Some(255) {
                    panel.draw(c, &theme, &pstate, *panel_hover);
                    dock.draw(c, &theme, &running, *dock_hover, launcher.is_some());
                    if let Some(item) = dock_hover
                        && menu.is_none()
                        && launcher.is_none()
                    {
                        dock.draw_tooltip(c, &theme, *item);
                    }
                    if let Some(m) = menu {
                        m.draw(c, &theme);
                    }
                    if let Some(l) = launcher {
                        l.draw(c, &theme, *screen, now);
                    }
                    if let Some(o) = osd {
                        o.draw(c, &theme, *screen, now);
                    }
                }
                if let Some(a) = lock_alpha {
                    shell::draw_lock(c, &theme, a, &date, &env.prefs.user, &env.prefs.hostname, false);
                }
                if let Some((power, a)) = shutdown {
                    shell::draw_power(c, &theme, a, power);
                }
            });
        }
        for d in dmg.iter() {
            self.conn.commit(&self.overlay, d.x, d.y, d.w, d.h);
        }
        self.stats.frame_us = (now_ns() - t0) / 1000;
    }

    pub fn frame(&mut self, now: u64) {
        self.update(now);
        self.draw_windows(now);
        self.collect_damage(now);
        self.draw_overlay(now);
    }
}
