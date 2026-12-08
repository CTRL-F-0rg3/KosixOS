use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::dev::InputEvent;
use rt::gpu::GpuClient;
use rt::time::{DateTime, now_ns};
use vise::{Canvas, Image, Rect};

use crate::apps::{Action, App, AppKind, Ctx, Pointer, Power, Stats};
use crate::chrome;
use crate::config::{Bind, Config, Prefs, SETTINGS_PATH};
use crate::input::{Event, Input, Key, KeyEvent};
use crate::shell::{self, Cursor, Dock, DockItem, Launcher, Menu, MenuCmd, MenuCtx, Osd, Panel, PanelHit, PanelState};
use crate::storage::Storage;
use crate::theme::PALETTES;
use crate::wallpaper;
use crate::wm::{self, Dir, Hit, WinId, Wm};

const FRAME_MS: u64 = 16;
const SAVE_DELAY_MS: u64 = 1200;
const POWER_MS: u64 = 700;
const DRAG_THRESHOLD: i32 = 4;
const LOCK_MS: u64 = 260;
const BTN_LEFT: u8 = 0;

pub struct Env {
    pub prefs: Prefs,
    pub storage: Storage,
    pub source: String,
}

impl Env {
    fn ctx(&self, now: u64, focused: bool, tiling: bool, stats: Stats) -> Ctx<'_> {
        Ctx {
            theme: &self.prefs.theme,
            now,
            focused,
            storage: &self.storage,
            prefs: &self.prefs,
            stats,
            tiling,
            config_source: &self.source,
            actions: Vec::new(),
        }
    }
}

struct Shutdown {
    power: Power,
    since: u64,
    sent: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drag {
    None,
    Pending { id: WinId, sx: i32, sy: i32, dx: i32, dy: i32 },
    Move { id: WinId, dx: i32, dy: i32, tiled: bool },
    Resize { id: WinId, edges: u8, start: Rect, sx: i32, sy: i32 },
    Ratio { path_len: usize, path: [bool; 16], vertical: bool, area: Rect },
    App { id: WinId },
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

#[derive(Clone, PartialEq, Debug)]
struct Snap {
    id: WinId,
    rect: Rect,
    alpha: u8,
    focused: bool,
    hover: bool,
    title: String,
}

pub struct Loom {
    gpu: GpuClient,
    screen: Rect,
    scene: Vec<u32>,
    wallpaper: Image,
    backdrop: Image,
    env: Env,
    binds: Vec<Bind>,
    wm: Wm,
    input: Input,
    dock: Dock,
    dock_apps: Vec<AppKind>,
    save_at: Option<u64>,
    shutdown: Option<Shutdown>,
    panel_hover: Option<PanelHit>,
    dock_hover: Option<DockItem>,
    hover_buttons: Option<WinId>,
    hover_app: Option<WinId>,
    menu: Option<Menu>,
    launcher: Option<Launcher>,
    lock: Option<Lock>,
    osd: Option<Osd>,
    drag: Drag,
    drop_target: Option<Rect>,
    cursor: Cursor,
    cursor_at: Rect,
    damage: Vec<Rect>,
    fb_damage: Vec<Rect>,
    snaps: Vec<Snap>,
    panel_sig: String,
    dock_sig: String,
    overlay_sig: String,
    ticks: BTreeMap<WinId, u64>,
    last_click: (u64, i32, i32),
    logo_tap: bool,
    minute: u64,
    stats: Stats,
}

impl Loom {
    pub fn new(mut gpu: GpuClient, storage: Storage, cfg: Config, now: u64) -> Self {
        let (w, h) = (gpu.width as i32, gpu.height as i32);
        let screen = Rect::new(0, 0, w, h);
        let prefs = cfg.prefs.clone();
        let dock = Dock::layout(screen, &cfg.dock, prefs.dock_icon);
        let mut input = Input::new(w, h);
        input.configure(prefs.polish_layout, prefs.repeat_delay, prefs.repeat_rate);
        input.configure_pointer(prefs.pointer_speed, prefs.natural_scroll);
        wm::configure(prefs.animations, prefs.buttons_right);
        let theme = prefs.theme;
        let wallpaper = wallpaper::generate(theme.palette, w, h, prefs.stars);
        let backdrop = vise::blur::frosted(&wallpaper, theme.blur);
        let area = Self::work_area(screen, &dock, theme.gaps);
        gpu.buffer().fill(0xFF00_0000);
        let mut loom = Loom {
            gpu,
            screen,
            scene: vec![0; (w * h) as usize],
            wallpaper,
            backdrop,
            wm: Wm::new(area, theme.gaps, prefs.tiling),
            env: Env { prefs, storage, source: cfg.source.clone() },
            binds: cfg.binds.clone(),
            input,
            dock,
            dock_apps: cfg.dock.clone(),
            save_at: None,
            shutdown: None,
            panel_hover: None,
            dock_hover: None,
            hover_buttons: None,
            hover_app: None,
            menu: None,
            launcher: None,
            lock: None,
            osd: None,
            drag: Drag::None,
            drop_target: None,
            cursor: Cursor::Arrow,
            cursor_at: Rect::default(),
            damage: vec![screen],
            fb_damage: Vec::new(),
            snaps: Vec::new(),
            panel_sig: String::new(),
            dock_sig: String::new(),
            overlay_sig: String::new(),
            ticks: BTreeMap::new(),
            last_click: (0, -100, -100),
            logo_tap: false,
            minute: 0,
            stats: Stats { frame_us: 0, windows: 0, width: w, height: h },
        };
        for kind in cfg.autostart.iter() {
            loom.open(*kind, now);
        }
        if let Some(e) = cfg.errors.first() {
            loom.notify(format!("Błąd konfiguracji: {e}"), now);
        }
        loom
    }

    fn work_area(screen: Rect, dock: &Dock, gap: i32) -> Rect {
        let g = gap.max(4);
        Rect::new(screen.x + g, shell::PANEL_H + g, dock.rect.x - g - screen.x - g, screen.h - shell::PANEL_H - 2 * g)
    }

    fn tiling(&self) -> bool {
        self.wm.ws().tiling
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

    fn open(&mut self, kind: AppKind, now: u64) -> WinId {
        let tiling = self.tiling();
        let app = {
            let ctx = self.env.ctx(now, true, tiling, self.stats);
            kind.create(&ctx)
        };
        self.open_app(app, now)
    }

    fn open_app(&mut self, app: Box<dyn App>, now: u64) -> WinId {
        let id = self.wm.open(app, now);
        self.close_overlays();
        id
    }

    fn close_overlays(&mut self) {
        self.menu = None;
        self.launcher = None;
    }

    fn regenerate_wallpaper(&mut self) {
        let (w, h) = (self.screen.w, self.screen.h);
        self.wallpaper = wallpaper::generate(self.env.prefs.theme.palette, w, h, self.env.prefs.stars);
        self.backdrop = vise::blur::frosted(&self.wallpaper, self.env.prefs.theme.blur);
        self.damage_all();
    }

    fn set_theme(&mut self, i: usize, now: u64) {
        let p = PALETTES[i % PALETTES.len()];
        let mut prefs = self.env.prefs.clone();
        prefs.theme.palette = p;
        prefs.theme.accent = p.accent;
        self.set_prefs(prefs, now);
        self.notify(format!("Motyw: {}", p.name), rt::time::now_ms().max(now));
    }

    fn set_tiling(&mut self, on: bool, now: u64) {
        self.wm.set_tiling(on, now);
        if self.env.prefs.tiling != on {
            self.env.prefs.tiling = on;
            self.save_at = Some(now + SAVE_DELAY_MS);
        }
        self.notify(String::from(if on { "Kafelkowanie włączone" } else { "Okna pływające" }), now);
        self.damage_all();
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
        if old.dock_icon != prefs.dock_icon || old.theme.gaps != prefs.theme.gaps {
            let area = Self::work_area(self.screen, &self.dock, prefs.theme.gaps);
            self.wm.set_area(area, prefs.theme.gaps, now);
        }
        if old.tiling != prefs.tiling {
            self.wm.set_tiling(prefs.tiling, now);
        }
        if old.hostname != prefs.hostname {
            let _ = rt::fs::write("sys:hostname", format!("{}\n", prefs.hostname).as_bytes());
        }
        wm::configure(prefs.animations, prefs.buttons_right);
        self.input.configure(prefs.polish_layout, prefs.repeat_delay, prefs.repeat_rate);
        self.input.configure_pointer(prefs.pointer_speed, prefs.natural_scroll);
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

    fn apply(&mut self, actions: Vec<Action>, source: Option<WinId>, now: u64) {
        for a in actions {
            match a {
                Action::Open(kind) => {
                    self.open(kind, now);
                }
                Action::OpenFile(path) => {
                    let tiling = self.tiling();
                    let app = {
                        let ctx = self.env.ctx(now, true, tiling, self.stats);
                        Box::new(crate::apps::notes::Notes::new(Some(&path), &ctx))
                    };
                    self.open_app(app, now);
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
                        self.wm.close(id, now);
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
            && l.leaving.is_none() && now >= l.since + LOCK_MS / 2 {
                l.leaving = Some(now);
            }
    }

    fn with_app<R>(&mut self, id: WinId, now: u64, f: impl FnOnce(&mut dyn App, Rect, &mut Ctx) -> R) -> Option<R> {
        let focused = self.wm.focused() == Some(id);
        let tiling = self.tiling();
        let stats = self.stats;
        let env = &self.env;
        let w = self.wm.windows.iter_mut().find(|w| w.id == id)?;
        let mut ctx = env.ctx(now, focused, tiling, stats);
        let area = w.content();
        let r = f(w.app.as_mut(), area, &mut ctx);
        let actions = core::mem::take(&mut ctx.actions);
        drop(ctx);
        self.apply(actions, Some(id), now);
        Some(r)
    }

    fn app_event(&mut self, id: WinId, ev: Pointer, now: u64) {
        let rect = self.wm.get(id).map(|w| w.rect);
        if self.with_app(id, now, |app, area, ctx| app.pointer(ev, area, ctx)) == Some(true)
            && let Some(r) = rect {
                self.damage(r);
            }
    }

    fn app_key(&mut self, id: WinId, ev: &KeyEvent, now: u64) {
        let rect = self.wm.get(id).map(|w| w.rect);
        if self.with_app(id, now, |app, _, ctx| app.key(ev, ctx)) == Some(true)
            && let Some(r) = rect {
                self.damage(r);
            }
    }

    pub fn feed(&mut self, events: &[InputEvent], now: u64) {
        for ev in events {
            self.input.feed(ev, now);
        }
        self.input.flush_pending();
        self.input.tick(now);
        for e in self.input.drain() {
            match e {
                Event::Motion { x, y } => self.motion(x, y, now),
                Event::Button { button, pressed: true } => self.press(button, now),
                Event::Button { button, pressed: false } => self.release(button, now),
                Event::Scroll { dy } => self.scroll(dy, now),
                Event::Key(k) => self.key(&k, now),
            }
        }
    }

    fn run_bind(&mut self, action: &str, now: u64) {
        let mut parts = action.split_whitespace();
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("");
        let focused = self.wm.focused();
        let dir = match arg {
            "left" => Some(Dir::Left),
            "right" => Some(Dir::Right),
            "up" => Some(Dir::Up),
            "down" => Some(Dir::Down),
            _ => None,
        };
        let num = arg.parse::<usize>().ok().filter(|n| (1..=wm::WORKSPACES).contains(n)).map(|n| n - 1);
        match cmd {
            "spawn" => {
                if let Some(k) = AppKind::from_id(arg) {
                    self.open(k, now);
                }
            }
            "launcher" => self.toggle_launcher(),
            "close" => {
                if let Some(id) = focused {
                    self.wm.close(id, now);
                }
            }
            "toggle-tiling" => {
                let on = !self.tiling();
                self.set_tiling(on, now);
            }
            "toggle-floating" => {
                if let Some(id) = focused {
                    self.wm.toggle_floating(id, now);
                }
            }
            "maximize" => {
                if let Some(id) = focused {
                    self.wm.toggle_maximize(id, now);
                }
            }
            "toggle-orientation" => {
                if let Some(id) = focused {
                    self.wm.toggle_orientation(id, now);
                }
            }
            "cycle" => {
                let ids = self.wm.stacking();
                if let Some(&first) = ids.iter().find(|id| self.wm.get(**id).is_some_and(|w| w.closing.is_none()))
                    && ids.len() > 1 {
                        self.wm.focus(first);
                    }
            }
            "lock" => self.lock(now),
            "next-theme" => {
                let i = self.env.prefs.theme.index() + 1;
                self.set_theme(i, now);
            }
            "focus" => {
                if let (Some(id), Some(d)) = (focused, dir)
                    && let Some(n) = self.wm.neighbor(id, d) {
                        self.wm.focus(n);
                    }
            }
            "move" => {
                if let (Some(id), Some(d)) = (focused, dir) {
                    self.wm.snap(id, d, now);
                }
            }
            "workspace" => {
                if let Some(n) = num {
                    self.switch_workspace(n, now);
                }
            }
            "send" => {
                if let (Some(id), Some(n)) = (focused, num) {
                    self.wm.send(id, n, now);
                    self.notify(format!("Okno przeniesione na obszar {}", n + 1), now);
                }
            }
            _ => self.notify(format!("Nieznana akcja: {action}"), now),
        }
    }

    fn switch_workspace(&mut self, n: usize, now: u64) {
        if n != self.wm.current {
            self.wm.switch(n, now);
            self.notify(format!("Obszar roboczy {}", n + 1), now);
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

    fn key(&mut self, ev: &KeyEvent, now: u64) {
        if self.shutdown.is_some() {
            return;
        }
        if ev.key == Key::Logo {
            if ev.pressed {
                self.logo_tap = true;
            } else if self.logo_tap {
                self.logo_tap = false;
                if self.lock.is_none() {
                    self.toggle_launcher();
                }
            }
            return;
        }
        if ev.pressed {
            self.logo_tap = false;
        }
        if self.lock.is_some() {
            if ev.pressed && matches!(ev.key, Key::Enter | Key::Space | Key::Escape) {
                self.unlock(now);
            }
            return;
        }
        if ev.pressed && !ev.repeat || ev.pressed && matches!(ev.key, Key::Left | Key::Right | Key::Up | Key::Down) {
            let name = ev.key.name();
            let bits = ev.mods.bits();
            if !name.is_empty()
                && let Some(b) = self.binds.iter().find(|b| b.mods == bits && b.key == name).cloned() {
                    self.run_bind(&b.action, now);
                    return;
                }
        }
        if let Some(l) = &mut self.launcher {
            if !ev.pressed {
                return;
            }
            match ev.key {
                Key::Escape => self.launcher = None,
                Key::Enter => {
                    let pick = l.results().get(l.selected).copied();
                    if let Some(k) = pick {
                        self.open(k, now);
                    }
                    self.launcher = None;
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
            if !ev.pressed {
                return;
            }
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
            return;
        }
        if let Some(id) = self.wm.focused() {
            self.app_key(id, ev, now);
        }
    }

    fn menu_cmd(&mut self, cmd: MenuCmd, now: u64) {
        let focused = self.wm.focused();
        match cmd {
            MenuCmd::Open(k) => {
                self.open(k, now);
            }
            MenuCmd::NewWindow => {
                if let Some(k) = focused.and_then(|id| self.wm.get(id)).map(|w| w.app.kind()) {
                    self.open(k, now);
                }
            }
            MenuCmd::Close => self.run_bind("close", now),
            MenuCmd::Minimize => {
                if let Some(id) = focused {
                    self.wm.minimize(id);
                }
            }
            MenuCmd::Maximize => self.run_bind("maximize", now),
            MenuCmd::ToggleFloating => self.run_bind("toggle-floating", now),
            MenuCmd::ToggleTiling => self.run_bind("toggle-tiling", now),
            MenuCmd::Orientation => self.run_bind("toggle-orientation", now),
            MenuCmd::NextTheme => self.run_bind("next-theme", now),
            MenuCmd::Workspace(n) => self.switch_workspace(n, now),
            MenuCmd::SendTo(n) => {
                if let Some(id) = focused {
                    self.wm.send(id, n, now);
                }
            }
            MenuCmd::Launcher => self.toggle_launcher(),
            MenuCmd::Lock => self.lock(now),
            MenuCmd::Power(p) => self.power(p, now),
        }
    }

    fn panel_state_parts(&self) -> (&'static str, &'static [&'static str]) {
        match self.wm.focused().and_then(|id| self.wm.get(id)) {
            Some(w) => (w.app.kind().name(), w.app.menus()),
            None => ("Kosix", &["Plik", "Widok", "Przejdź"]),
        }
    }

    fn clock(&self) -> String {
        let p = &self.env.prefs;
        shell::clock_label(&DateTime::now(p.timezone), p.clock_seconds, p.clock_date)
    }

    fn occupied(&self) -> [bool; wm::WORKSPACES] {
        let mut o = [false; wm::WORKSPACES];
        for w in self.wm.windows.iter().filter(|w| w.closing.is_none()) {
            o[w.workspace] = true;
        }
        o
    }

    fn panel(&self, clock: &str) -> Panel {
        let (app, menus) = self.panel_state_parts();
        let st = PanelState {
            app,
            menus,
            workspace: self.wm.current,
            occupied: self.occupied(),
            tiling: self.tiling(),
            clock,
            open_menu: self.menu.as_ref().map(|m| m.hit),
            layout: "PL",
        };
        Panel::layout(self.screen, &st)
    }

    fn open_menu(&mut self, hit: PanelHit, clock: &str) {
        let panel = self.panel(clock);
        let (_, menus) = self.panel_state_parts();
        let name = match hit {
            PanelHit::Menu(i) => menus.get(i).copied().unwrap_or(""),
            _ => "",
        };
        let focused = self.wm.focused().and_then(|id| self.wm.get(id));
        let mctx = MenuCtx {
            app: focused.map(|w| w.app.kind()),
            has_window: focused.is_some(),
            tiling: self.tiling(),
            floating: focused.is_some_and(|w| w.floating || !self.tiling()),
            workspace: self.wm.current,
        };
        let items = shell::menu_items(hit, name, &mctx);
        if items.is_empty() {
            self.menu = None;
            return;
        }
        self.menu = Some(Menu::new(hit, panel.anchor(hit), items, self.screen));
    }

    fn set_cursor(&mut self, c: Cursor) {
        self.cursor = c;
    }

    fn motion(&mut self, x: i32, y: i32, now: u64) {
        match self.drag {
            Drag::Pending { id, sx, sy, dx, dy } => {
                if (x - sx).abs() + (y - sy).abs() >= DRAG_THRESHOLD {
                    let maximized = self.wm.get(id).is_some_and(|w| w.maximized);
                    let tiled = self.wm.get(id).is_some_and(|w| self.wm.is_tiled(w));
                    let (mut dx, dy) = (dx, dy);
                    if maximized {
                        let size = self.wm.get(id).map(|w| w.float_rect).unwrap_or_default();
                        if let Some(w) = self.wm.get_mut(id) {
                            w.maximized = false;
                        }
                        let full = self.wm.area.w.max(1);
                        dx = dx * size.w / full;
                        let r = Rect::new(x - dx, y - dy, size.w, size.h);
                        self.wm.place(id, r);
                        self.wm.relayout(now, true);
                    }
                    if tiled
                        && let Some(w) = self.wm.get_mut(id) {
                            w.dragging = true;
                        }
                    self.drag = Drag::Move { id, dx, dy, tiled: tiled && !maximized };
                    self.motion(x, y, now);
                }
            }
            Drag::Move { id, dx, dy, tiled } => {
                self.set_cursor(Cursor::Move);
                let Some(cur) = self.wm.get(id).map(|w| w.rect) else {
                    self.drag = Drag::None;
                    return;
                };
                let area = self.wm.area;
                let ny = (y - dy).clamp(shell::PANEL_H, area.bottom() - wm::TITLE_H);
                let r = Rect::new(x - dx, ny, cur.w, cur.h);
                if tiled {
                    if let Some(w) = self.wm.get_mut(id) {
                        w.rect = r;
                    }
                    let target = self.wm.tile_at(x, y, id).map(|t| t.1);
                    if target != self.drop_target {
                        if let Some(t) = self.drop_target {
                            self.damage(t.outset(4));
                        }
                        if let Some(t) = target {
                            self.damage(t.outset(4));
                        }
                        self.drop_target = target;
                    }
                } else {
                    self.wm.place(id, r);
                }
            }
            Drag::Resize { id, edges, start, sx, sy } => {
                let (dx, dy) = (x - sx, y - sy);
                let (mw, mh) = self.wm.get(id).map(|w| w.app.min_size()).unwrap_or((200, 150));
                let mut r = start;
                if edges & wm::RESIZE_L != 0 {
                    let nx = (start.x + dx).min(start.right() - mw);
                    r.w = start.right() - nx;
                    r.x = nx;
                }
                if edges & wm::RESIZE_R != 0 {
                    r.w = (start.w + dx).max(mw);
                }
                if edges & wm::RESIZE_T != 0 {
                    let ny = (start.y + dy).min(start.bottom() - mh).max(shell::PANEL_H);
                    r.h = start.bottom() - ny;
                    r.y = ny;
                }
                if edges & wm::RESIZE_B != 0 {
                    r.h = (start.h + dy).max(mh);
                }
                self.wm.place(id, r);
            }
            Drag::Ratio { path_len, path, vertical, area } => {
                let ratio = if vertical { (x - area.x) * 1000 / area.w.max(1) } else { (y - area.y) * 1000 / area.h.max(1) };
                self.wm.set_ratio(&path[..path_len], ratio, now);
                self.damage(area.outset(chrome::SHADOW_PAD));
            }
            Drag::App { id } => self.app_event(id, Pointer::Move { x, y, held: true }, now),
            Drag::None => self.hover(x, y, now),
        }
    }

    fn hover(&mut self, x: i32, y: i32, now: u64) {
        let mut cursor = Cursor::Arrow;
        if self.lock.is_some() {
            self.set_cursor(cursor);
            return;
        }
        if let Some(l) = &mut self.launcher {
            let h = l.item_at(Launcher::rect(self.screen), x, y);
            if h != l.hover {
                l.hover = h;
            }
            self.set_cursor(if h.is_some() { Cursor::Hand } else { cursor });
            return;
        }
        let clock = self.clock();
        let panel = self.panel(&clock);
        let panel_hit = panel.hit(x, y);
        if let Some(m) = &mut self.menu {
            m.hover = m.item_at(x, y);
            if let Some(h @ (PanelHit::Menu(_) | PanelHit::Logo)) = panel_hit
                && h != m.hit {
                    self.open_menu(h, &clock);
                }
        }
        self.panel_hover = panel_hit;
        let dock_hit = if self.menu.is_none() { self.dock.item_at(x, y).map(|d| d.0) } else { None };
        if dock_hit != self.dock_hover {
            self.dock_hover = dock_hit;
        }
        if dock_hit.is_some() || panel_hit.is_some() {
            cursor = Cursor::Hand;
        }
        let hit = if panel_hit.is_none() && dock_hit.is_none() && self.menu.is_none() { self.wm.hit(x, y) } else { None };
        let buttons = match hit {
            Some(Hit::Close(id) | Hit::Minimize(id) | Hit::Maximize(id)) => Some(id),
            _ => None,
        };
        self.hover_buttons = buttons;
        match hit {
            Some(Hit::Resize(_, e)) => {
                cursor = match e {
                    wm::RESIZE_L | wm::RESIZE_R => Cursor::ResizeH,
                    wm::RESIZE_T | wm::RESIZE_B => Cursor::ResizeV,
                    e if e == wm::RESIZE_L | wm::RESIZE_T || e == wm::RESIZE_R | wm::RESIZE_B => Cursor::ResizeNwse,
                    _ => Cursor::ResizeNesw,
                }
            }
            None if panel_hit.is_none() && dock_hit.is_none() => {
                if let Some(h) = self.handle_at(x, y) {
                    cursor = if h.vertical { Cursor::ResizeH } else { Cursor::ResizeV };
                }
            }
            _ => {}
        }
        let content = match hit {
            Some(Hit::Content(id)) => Some(id),
            _ => None,
        };
        if content != self.hover_app {
            if let Some(old) = self.hover_app {
                self.app_event(old, Pointer::Leave, now);
            }
            self.hover_app = content;
        }
        if let Some(id) = content {
            self.app_event(id, Pointer::Move { x, y, held: false }, now);
        }
        self.set_cursor(cursor);
    }

    fn handle_at(&self, x: i32, y: i32) -> Option<wm::Handle> {
        if !self.tiling() {
            return None;
        }
        self.wm.tile_layout().1.into_iter().find(|h| h.rect.outset(2).contains(x, y))
    }

    fn press(&mut self, button: u8, now: u64) {
        let (x, y) = (self.input.x, self.input.y);
        self.logo_tap = false;
        let double = button == BTN_LEFT && now - self.last_click.0 < self.env.prefs.double_click && (x - self.last_click.1).abs() < 5 && (y - self.last_click.2).abs() < 5;
        if button == BTN_LEFT {
            self.last_click = if double { (0, -100, -100) } else { (now, x, y) };
        }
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
        let clock = self.clock();
        let panel_hit = self.panel(&clock).hit(x, y);
        if let Some(m) = &self.menu {
            let hit_menu = m.hit;
            let cmd = m.item_at(x, y).and_then(|i| m.items[i].cmd);
            let inside = m.rect.contains(x, y);
            if let Some(c) = cmd {
                self.menu = None;
                self.menu_cmd(c, now);
                return;
            }
            if inside {
                return;
            }
            self.menu = None;
            if panel_hit == Some(hit_menu) {
                return;
            }
        }
        if let Some(h) = panel_hit {
            match h {
                PanelHit::Logo | PanelHit::Menu(_) => self.open_menu(h, &clock),
                PanelHit::Workspace(i) => self.switch_workspace(i, now),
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
            return;
        }
        match self.wm.hit(x, y) {
            Some(hit) => {
                let id = match hit {
                    Hit::Close(id) | Hit::Minimize(id) | Hit::Maximize(id) | Hit::Title(id) | Hit::Content(id) | Hit::Resize(id, _) => id,
                };
                self.wm.focus(id);
                let rect = self.wm.get(id).map(|w| w.rect).unwrap_or_default();
                let modifier = self.input.mods.logo || self.input.mods.alt;
                match hit {
                    _ if button != BTN_LEFT => {
                        if let Hit::Content(id) = hit {
                            self.app_event(id, Pointer::Down { x, y, button, double: false }, now);
                        }
                    }
                    Hit::Close(id) => self.wm.close(id, now),
                    Hit::Minimize(id) => self.wm.minimize(id),
                    Hit::Maximize(id) => self.wm.toggle_maximize(id, now),
                    Hit::Title(id) if double => {
                        self.drag = Drag::None;
                        self.wm.toggle_maximize(id, now);
                    }
                    Hit::Title(id) => self.drag = Drag::Pending { id, sx: x, sy: y, dx: x - rect.x, dy: y - rect.y },
                    Hit::Content(id) if modifier => self.drag = Drag::Pending { id, sx: x, sy: y, dx: x - rect.x, dy: y - rect.y },
                    Hit::Content(id) => {
                        self.drag = Drag::App { id };
                        self.app_event(id, Pointer::Down { x, y, button, double }, now);
                    }
                    Hit::Resize(id, edges) => self.drag = Drag::Resize { id, edges, start: rect, sx: x, sy: y },
                }
            }
            None => {
                if let Some(h) = self.handle_at(x, y) {
                    let mut path = [false; 16];
                    let n = h.path.len().min(16);
                    path[..n].copy_from_slice(&h.path[..n]);
                    self.drag = Drag::Ratio { path_len: n, path, vertical: h.vertical, area: h.area };
                }
            }
        }
    }

    fn dock_app(&mut self, kind: AppKind, now: u64) {
        let ids = self.wm.running(kind);
        if ids.is_empty() {
            self.open(kind, now);
            return;
        }
        let focused = self.wm.focused();
        let current = self.wm.current;
        let here: Vec<WinId> = ids.iter().copied().filter(|id| self.wm.get(*id).is_some_and(|w| w.workspace == current && !w.minimized)).collect();
        if let Some(&m) = ids.iter().find(|id| self.wm.get(**id).is_some_and(|w| w.minimized)) {
            self.wm.restore(m, now);
        } else if here.is_empty() {
            self.wm.restore(ids[0], now);
        } else if focused.is_some_and(|f| here.contains(&f)) && here.len() > 1 {
            let order = self.wm.stacking();
            if let Some(&bottom) = order.iter().find(|id| here.contains(id)) {
                self.wm.focus(bottom);
            }
        } else if let Some(&top) = self.wm.stacking().iter().rev().find(|id| here.contains(id)) {
            self.wm.focus(top);
        }
    }

    fn release(&mut self, button: u8, now: u64) {
        let (x, y) = (self.input.x, self.input.y);
        let drag = core::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Move { id, tiled: true, .. } => {
                if let Some(w) = self.wm.get_mut(id) {
                    w.dragging = false;
                }
                if let Some((other, _)) = self.wm.tile_at(x, y, id) {
                    self.wm.swap(id, other, now);
                }
                if let Some(t) = self.drop_target.take() {
                    self.damage(t.outset(4));
                }
                self.wm.relayout(now, true);
            }
            Drag::App { id } if button == BTN_LEFT => self.app_event(id, Pointer::Up { x, y }, now),
            Drag::App { .. } => self.drag = drag,
            _ => {}
        }
        if self.drag == Drag::None {
            self.hover(x, y, now);
        }
    }

    fn scroll(&mut self, dy: i32, now: u64) {
        if self.lock.is_some() || self.launcher.is_some() {
            return;
        }
        let (x, y) = (self.input.x, self.input.y);
        if let Some(Hit::Content(id)) = self.wm.hit(x, y) {
            self.app_event(id, Pointer::Scroll { x, y, dy }, now);
        } else if self.panel(&self.clock()).hit(x, y).is_some_and(|h| matches!(h, PanelHit::Workspace(_))) {
            let n = (self.wm.current as i32 + dy.signum()).clamp(0, wm::WORKSPACES as i32 - 1) as usize;
            self.switch_workspace(n, now);
        }
    }

    pub fn next_wake(&self, now: u64) -> u64 {
        if self.animating(now) {
            return now + FRAME_MS;
        }
        let period = if self.env.prefs.clock_seconds { 1000 } else { 60_000 };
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
        if let Some(v) = self.input.next_deadline() {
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
        self.wm.animating(now)
            || self.lock.as_ref().is_some_and(|l| l.animating(now))
            || self.osd.as_ref().is_some_and(|o| now < o.since + 160 || now + 260 >= o.until)
            || matches!(self.drag, Drag::Move { .. } | Drag::Resize { .. })
            || self.shutdown.as_ref().is_some_and(|s| now < s.since + 300)
    }

    fn update(&mut self, now: u64) {
        if self.save_at.is_some_and(|t| now >= t) {
            self.save_prefs(now);
        }
        self.finish_power(now);
        self.wm.step(now);
        if self.wm.reap(now) {
            let ids: Vec<WinId> = self.wm.windows.iter().map(|w| w.id).collect();
            self.ticks.retain(|id, _| ids.contains(id));
        }
        let mut due = Vec::new();
        for w in self.wm.windows.iter().filter(|w| w.closing.is_none()) {
            if let Some(iv) = w.app.tick_interval() {
                let next = *self.ticks.entry(w.id).or_insert(now + iv);
                if now >= next {
                    due.push((w.id, iv));
                }
            }
        }
        for (id, iv) in due {
            self.ticks.insert(id, now + iv);
            let visible = self.wm.get(id).is_some_and(|w| w.workspace == self.wm.current && !w.minimized);
            let rect = self.wm.get(id).map(|w| w.rect);
            if self.with_app(id, now, |app, _, ctx| app.tick(ctx)) == Some(true) && visible
                && let Some(r) = rect {
                    self.damage(r);
                }
        }
        if let Some(o) = &self.osd
            && now >= o.until {
                let r = o.rect(self.screen).outset(40);
                self.osd = None;
                self.damage(r);
            }
        if let Some(l) = &self.lock
            && l.leaving.is_some_and(|t| now >= t + LOCK_MS) {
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
        self.stats.windows = self.wm.windows.iter().filter(|w| w.closing.is_none()).count();
    }

    fn collect_damage(&mut self, now: u64) {
        let focused = self.wm.focused();
        let snaps: Vec<Snap> = self
            .wm
            .stacking()
            .into_iter()
            .filter_map(|id| self.wm.get(id))
            .map(|w| Snap { id: w.id, rect: w.rect, alpha: w.alpha(now), focused: focused == Some(w.id), hover: self.hover_buttons == Some(w.id), title: w.app.title() })
            .collect();
        let order_changed = snaps.len() != self.snaps.len() || snaps.iter().zip(self.snaps.iter()).any(|(a, b)| a.id != b.id);
        let mut dmg = Vec::new();
        if order_changed {
            for s in self.snaps.iter().chain(snaps.iter()) {
                dmg.push(chrome::bounds(s.rect));
            }
        } else {
            for (a, b) in snaps.iter().zip(self.snaps.iter()) {
                if a != b {
                    if a.rect != b.rect || a.focused != b.focused {
                        dmg.push(chrome::bounds(a.rect));
                        dmg.push(chrome::bounds(b.rect));
                    } else {
                        dmg.push(a.rect.outset(2));
                    }
                }
            }
        }
        self.snaps = snaps;
        for r in dmg {
            self.damage(r);
        }

        let clock = self.clock();
        let (app, _) = self.panel_state_parts();
        let panel_sig = format!("{app}|{clock}|{}|{:?}|{}|{:?}|{:?}", self.wm.current, self.occupied(), self.tiling(), self.panel_hover, self.menu.as_ref().map(|m| m.hit));
        if panel_sig != self.panel_sig {
            self.panel_sig = panel_sig;
            self.damage(Rect::new(0, 0, self.screen.w, shell::PANEL_H));
        }
        let running: Vec<(AppKind, bool)> = self.running();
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
            && (self.animating(now) || now + 300 >= o.until) {
                let r = o.rect(self.screen).outset(40);
                self.damage(r);
            }
    }

    fn running(&self) -> Vec<(AppKind, bool)> {
        let focused = self.wm.focused();
        let mut v: Vec<(AppKind, bool)> = Vec::new();
        for w in self.wm.windows.iter().filter(|w| w.closing.is_none()) {
            let f = focused == Some(w.id);
            match v.iter_mut().find(|e| e.0 == w.app.kind()) {
                Some(e) => e.1 |= f,
                None => v.push((w.app.kind(), f)),
            }
        }
        v.sort();
        v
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

    fn render(&mut self, now: u64) {
        let mut dmg = core::mem::take(&mut self.damage);
        if dmg.is_empty() {
            return;
        }
        Self::merge(&mut dmg, self.screen);
        let t0 = now_ns();
        let clock = self.clock();
        let (app_name, menus) = self.panel_state_parts();
        let pstate = PanelState {
            app: app_name,
            menus,
            workspace: self.wm.current,
            occupied: self.occupied(),
            tiling: self.tiling(),
            clock: &clock,
            open_menu: self.menu.as_ref().map(|m| m.hit),
            layout: "PL",
        };
        let panel = Panel::layout(self.screen, &pstate);
        let running = self.running();
        let focused = self.wm.focused();
        let order = self.wm.stacking();
        let tiling = self.tiling();
        let date = DateTime::now(self.env.prefs.timezone);
        let lock_alpha = self.lock.as_ref().map(|l| l.alpha(now));
        let shutdown = self.shutdown.as_ref().map(|s| (s.power, (vise::anim::progress(s.since, now, 300) * 255 / 1024) as u8));
        let Loom { scene, wallpaper, backdrop, env, wm, dock, menu, launcher, osd, stats, screen, drop_target, panel_hover, dock_hover, hover_buttons, .. } = self;
        let theme = env.prefs.theme;
        let mut actions = Vec::new();
        let mut c = Canvas::new(scene, screen.w, screen.h).with_backdrop(backdrop);
        for d in dmg.iter() {
            c.clipped(*d, |c| {
                c.blit_region(wallpaper, *d);
                if lock_alpha != Some(255) {
                    for id in order.iter() {
                        let Some(w) = wm.windows.iter_mut().find(|w| w.id == *id) else { continue };
                        if !chrome::bounds(w.rect).intersects(d) {
                            continue;
                        }
                        let is_focused = focused == Some(*id);
                        let tiled = wm.workspaces[w.workspace].tiling && !w.floating && !w.maximized;
                        let mut ctx = env.ctx(now, is_focused, tiling, *stats);
                        chrome::draw(c, w, &theme, is_focused, *hover_buttons == Some(*id), tiled, &mut ctx);
                        actions.append(&mut ctx.actions);
                    }
                    if let Some(t) = drop_target {
                        vise::vise! { c =>
                            rect(*t) { radius: theme.radius; fill: theme.accent.with_alpha(50); border: 2, theme.accent.fade(200); }
                        }
                    }
                    panel.draw(c, &theme, &pstate, *panel_hover);
                    dock.draw(c, &theme, &running, *dock_hover, launcher.is_some());
                    if let Some(item) = dock_hover
                        && menu.is_none() && launcher.is_none() {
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
        self.stats.frame_us = (now_ns() - t0) / 1000;
        self.fb_damage.extend(dmg);
        if !actions.is_empty() {
            self.apply(actions, None, now);
        }
    }

    fn present(&mut self) {
        let (cx, cy) = (self.input.x, self.input.y);
        let cur = shell::cursor_rect(self.cursor, cx, cy);
        if cur != self.cursor_at {
            self.fb_damage.push(self.cursor_at);
            self.fb_damage.push(cur);
        }
        let mut rects = core::mem::take(&mut self.fb_damage);
        rects.retain(|r| !r.intersect(&self.screen).is_empty());
        if rects.is_empty() {
            return;
        }
        rects.push(cur);
        Self::merge(&mut rects, self.screen);
        let w = self.screen.w;
        let h = self.screen.h;
        let accent = self.env.prefs.theme.accent;
        let fb = self.gpu.buffer();
        for r in rects.iter() {
            let r = r.intersect(&self.screen);
            for y in r.y..r.bottom() {
                let o = (y * w + r.x) as usize;
                fb[o..o + r.w as usize].copy_from_slice(&self.scene[o..o + r.w as usize]);
            }
        }
        {
            let mut c = Canvas::new(fb, w, h);
            shell::draw_cursor(&mut c, self.cursor, cx, cy, accent);
        }
        self.cursor_at = cur;
        for r in rects.iter() {
            let r = r.intersect(&self.screen);
            self.gpu.present(r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        }
    }

    pub fn frame(&mut self, now: u64) {
        self.update(now);
        self.collect_damage(now);
        self.render(now);
        self.present();
    }
}
