//! Runs [`egui`] applications as KosixOS windows (the eframe API on top of wire).

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::str::FromStr;
use std::time::{Duration, Instant};

use egui::{Context, CursorIcon, Event, Key, Modifiers, MouseWheelUnit, PointerButton, RawInput, Rect, Vec2, ViewportCommand, pos2, vec2};
use sys_theme::Theme as SysTheme;
use wire::{Conn, Pointer, Surface};

pub use egui;

const THEME_CHECK_MS: u64 = 2000;
const FRAME_MS: u64 = 16;

#[derive(Clone, Debug, Default)]
pub struct ViewportBuilder {
    pub title: Option<String>,
    pub app_id: Option<String>,
    pub inner_size: Option<Vec2>,
    pub min_inner_size: Option<Vec2>,
    pub transparent: Option<bool>,
    pub decorations: Option<bool>,
    pub resizable: Option<bool>,
}

impl ViewportBuilder {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_app_id(mut self, id: impl Into<String>) -> Self {
        self.app_id = Some(id.into());
        self
    }

    pub fn with_inner_size(mut self, size: impl Into<Vec2>) -> Self {
        self.inner_size = Some(size.into());
        self
    }

    pub fn with_min_inner_size(mut self, size: impl Into<Vec2>) -> Self {
        self.min_inner_size = Some(size.into());
        self
    }

    pub fn with_transparent(mut self, v: bool) -> Self {
        self.transparent = Some(v);
        self
    }

    pub fn with_decorations(mut self, v: bool) -> Self {
        self.decorations = Some(v);
        self
    }

    pub fn with_resizable(mut self, v: bool) -> Self {
        self.resizable = Some(v);
        self
    }

    /// Window icons come from the `.app` file on KosixOS; kept for API compatibility.
    pub fn with_icon<T>(self, _icon: T) -> Self {
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Debug)]
pub struct NativeOptions {
    pub viewport: ViewportBuilder,
    /// Follow the KosixOS theme (dark/light, accent, radii) and its changes.
    pub follow_system_theme: bool,
    /// Used when `follow_system_theme` is off; the accent still comes from the system.
    pub default_theme: Theme,
    pub persist_window: bool,
    pub centered: bool,
}

impl Default for NativeOptions {
    fn default() -> NativeOptions {
        NativeOptions { viewport: ViewportBuilder::default(), follow_system_theme: true, default_theme: Theme::Dark, persist_window: false, centered: false }
    }
}

/// Key/value store kept in `~/.config/kosix/eframe-<app>.conf`.
pub trait Storage {
    fn get_string(&self, key: &str) -> Option<String>;
    fn set_string(&mut self, key: &str, value: String);
    fn flush(&mut self);
}

/// Reads a value saved with [`set_value`]; anything with `FromStr` works.
pub fn get_value<T: FromStr>(storage: &dyn Storage, key: &str) -> Option<T> {
    storage.get_string(key)?.parse().ok()
}

pub fn set_value<T: fmt::Display>(storage: &mut dyn Storage, key: &str, value: &T) {
    storage.set_string(key, value.to_string());
}

pub const APP_KEY: &str = "app";

struct FileStorage {
    path: Option<PathBuf>,
    values: BTreeMap<String, String>,
    dirty: bool,
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl FileStorage {
    fn open(app: &str) -> FileStorage {
        let name: String = app.chars().map(|c| if c.is_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
        let path = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/kosix").join(format!("eframe-{name}.conf")));
        let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let values = text.lines().filter_map(|line| line.split_once('=')).map(|(k, v)| (unescape(k), unescape(v))).collect();
        FileStorage { path, values, dirty: false }
    }
}

impl Storage for FileStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.values.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        if self.values.get(key) != Some(&value) {
            self.values.insert(key.to_string(), value);
            self.dirty = true;
        }
    }

    fn flush(&mut self) {
        let Some(path) = self.path.as_ref().filter(|_| self.dirty) else {
            return;
        };
        let mut text = String::new();
        for (k, v) in &self.values {
            text.push_str(&escape(&k.replace('=', "_")));
            text.push('=');
            text.push_str(&escape(v));
            text.push('\n');
        }
        let saved = path.parent().is_none_or(|dir| std::fs::create_dir_all(dir).is_ok()) && std::fs::write(path, text).is_ok();
        if saved {
            self.dirty = false;
        }
    }
}

pub struct IntegrationInfo {
    pub cpu_usage: Option<f32>,
}

pub struct CreationContext<'s> {
    pub egui_ctx: Context,
    pub integration_info: IntegrationInfo,
    pub storage: Option<&'s dyn Storage>,
}

pub struct Frame {
    storage: FileStorage,
    close: bool,
    info: IntegrationInfo,
}

impl Frame {
    pub fn storage(&self) -> Option<&dyn Storage> {
        Some(&self.storage)
    }

    pub fn storage_mut(&mut self) -> Option<&mut (dyn Storage + 'static)> {
        Some(&mut self.storage)
    }

    /// Older eframe API; same as sending [`ViewportCommand::Close`].
    pub fn close(&mut self) {
        self.close = true;
    }

    pub fn info(&self) -> &IntegrationInfo {
        &self.info
    }

    pub fn is_web(&self) -> bool {
        false
    }
}

pub trait App {
    fn update(&mut self, ctx: &Context, frame: &mut Frame);

    fn save(&mut self, _storage: &mut dyn Storage) {}

    fn on_exit(&mut self) {}

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(30)
    }

    /// KosixOS: called every [`App::tick_interval`], also when there is no
    /// input, for work that does not arrive as window events (a background
    /// engine, a socket). Call `ctx.request_repaint()` to get a new frame.
    fn tick(&mut self, _ctx: &Context) {}

    fn tick_interval(&self) -> Option<Duration> {
        None
    }

    /// Background behind all panels, as linear RGBA in 0..=1.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let c = visuals.panel_fill;
        [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, visuals.window_alpha as f32 / 255.0]
    }
}

pub type DynError = Box<dyn std::error::Error + Send + Sync>;
pub type AppCreator<'app> = Box<dyn 'app + FnOnce(&CreationContext<'_>) -> std::result::Result<Box<dyn 'app + App>, DynError>>;

#[derive(Debug)]
pub enum Error {
    /// The compositor did not answer (not running under a desktop session).
    NoCompositor,
    AppCreation(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoCompositor => write!(f, "brak połączenia z kompozytorem"),
            Error::AppCreation(e) => write!(f, "nie udało się uruchomić aplikacji: {e}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T = (), E = Error> = std::result::Result<T, E>;

fn key_of(usage: u16) -> Option<Key> {
    const LETTERS: [Key; 26] = [Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J, Key::K, Key::L, Key::M, Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z];
    const DIGITS: [Key; 10] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::Num0];
    const FKEYS: [Key; 12] = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12];
    Some(match usage {
        0x04..=0x1D => LETTERS[(usage - 0x04) as usize],
        0x1E..=0x27 => DIGITS[(usage - 0x1E) as usize],
        0x28 | 0x58 => Key::Enter,
        0x29 => Key::Escape,
        0x2A => Key::Backspace,
        0x2B => Key::Tab,
        0x2C => Key::Space,
        0x2D | 0x56 => Key::Minus,
        0x2E => Key::Equals,
        0x57 => Key::Plus,
        0x3A..=0x45 => FKEYS[(usage - 0x3A) as usize],
        0x49 => Key::Insert,
        0x4A => Key::Home,
        0x4B => Key::PageUp,
        0x4C => Key::Delete,
        0x4D => Key::End,
        0x4E => Key::PageDown,
        0x4F => Key::ArrowRight,
        0x50 => Key::ArrowLeft,
        0x51 => Key::ArrowDown,
        0x52 => Key::ArrowUp,
        _ => return None,
    })
}

fn modifiers(mods: u8) -> Modifiers {
    let ctrl = mods & wire::MOD_CTRL != 0;
    Modifiers { alt: mods & wire::MOD_ALT != 0, ctrl, shift: mods & wire::MOD_SHIFT != 0, mac_cmd: false, command: ctrl }
}

fn button_of(b: u8) -> PointerButton {
    match b {
        1 => PointerButton::Secondary,
        2 => PointerButton::Middle,
        3 => PointerButton::Extra1,
        4 => PointerButton::Extra2,
        _ => PointerButton::Primary,
    }
}

fn cursor_of(c: CursorIcon) -> u64 {
    match c {
        CursorIcon::PointingHand => wire::CURSOR_HAND,
        CursorIcon::Text | CursorIcon::VerticalText => wire::CURSOR_TEXT,
        _ => wire::CURSOR_ARROW,
    }
}

struct Runner {
    conn: Conn,
    surface: Surface,
    ctx: Context,
    theme: SysTheme,
    theme_stamp: Option<(String, u64)>,
    theme_checked: u64,
    forced_dark: Option<bool>,
    events: Vec<Event>,
    mods: Modifiers,
    cursor: u64,
    title: String,
    children: Vec<Child>,
    alpha: u8,
    start: Instant,
}

impl Runner {
    fn apply_theme(&mut self) {
        let mut theme = self.theme.clone();
        match self.forced_dark {
            Some(true) if !theme.dark => theme = SysTheme::dark().with_accent(theme.palette.accent),
            Some(false) if theme.dark => theme = SysTheme::light().with_accent(theme.palette.accent),
            _ => {}
        }
        self.ctx.set_kosix_theme(&theme);
        self.alpha = theme.app_alpha;
        let mut style = wire::WindowStyle::default();
        if theme.app_alpha < 255 {
            style.flags |= wire::STYLE_BLUR_BEHIND;
        }
        self.conn.style(&self.surface, style);
    }

    fn theme_changed(&mut self, now: u64) -> bool {
        if now < self.theme_checked + THEME_CHECK_MS {
            return false;
        }
        self.theme_checked = now;
        let stamp = rt::config::active(sys_theme::CONFIG_NAME);
        if stamp == self.theme_stamp || self.forced_dark.is_some() {
            return false;
        }
        self.theme_stamp = stamp;
        self.theme = SysTheme::load_personal();
        self.apply_theme();
        true
    }

    fn feed(&mut self, ev: wire::Event) -> Option<bool> {
        match ev {
            wire::Event::Configure { w, h, .. } if w > 0 && h > 0 && (w, h) != (self.surface.w, self.surface.h) => {
                self.surface.resize(w, h);
            }
            wire::Event::Configure { .. } => return Some(false),
            wire::Event::Close { .. } => return None,
            wire::Event::State(_) => {
                self.theme = SysTheme::load_personal();
                self.apply_theme();
            }
            wire::Event::Pointer { ev, .. } => match ev {
                Pointer::Move { x, y, .. } => self.events.push(Event::PointerMoved(pos2(x as f32, y as f32))),
                Pointer::Down { x, y, button, double } => {
                    let pos = pos2(x as f32, y as f32);
                    let button = button_of(button);
                    self.events.push(Event::PointerButton { pos, button, pressed: true, modifiers: self.mods });
                    if double {
                        self.events.push(Event::DoubleClick { pos, button });
                    }
                }
                Pointer::Up { x, y, button } => self.events.push(Event::PointerButton { pos: pos2(x as f32, y as f32), button: button_of(button), pressed: false, modifiers: self.mods }),
                Pointer::Scroll { x, y, dy, dx } => {
                    self.events.push(Event::PointerMoved(pos2(x as f32, y as f32)));
                    let (h, v) = (-(dx as f32), -(dy as f32));
                    let delta = if self.mods.shift { vec2(v + h, 0.0) } else { vec2(h, v) };
                    self.events.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta, modifiers: self.mods });
                }
                Pointer::Leave => self.events.push(Event::PointerGone),
                Pointer::Relative { .. } => {}
            },
            wire::Event::Key { key, .. } => {
                self.mods = modifiers(key.mods);
                if let Some(k) = key_of(key.usage) {
                    self.events.push(Event::Key { key: k, physical_key: Some(k), pressed: key.pressed, repeat: key.repeat, modifiers: self.mods });
                }
                let ctrl_only = key.mods & wire::MOD_CTRL != 0 && key.mods & wire::MOD_ALTGR == 0;
                if key.pressed && !ctrl_only
                    && let Some(c) = key.text.filter(|c| !c.is_control()) {
                        self.events.push(Event::Text(c.to_string()));
                    }
            }
            _ => return Some(false),
        }
        Some(true)
    }

    fn render(&mut self, app: &mut dyn App, frame: &mut Frame) -> Option<Duration> {
        let (w, h) = (self.surface.w, self.surface.h);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w as f32, h as f32))),
            time: Some(self.start.elapsed().as_secs_f64()),
            predicted_dt: FRAME_MS as f32 / 1000.0,
            modifiers: self.mods,
            events: std::mem::take(&mut self.events),
            focused: true,
        };
        let out = self.ctx.run(raw, |ctx| app.update(ctx, frame));
        let clear = app.clear_color(&self.ctx.style().visuals);
        let c8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let bg = vise::Color::rgba(c8(clear[0]), c8(clear[1]), c8(clear[2]), c8(clear[3]).min(self.alpha.max(c8(clear[3]))));
        let stride = self.surface.stride as i32;
        let area = vise::Rect::new(0, 0, w, h);
        let mut canvas = vise::Canvas::new(self.surface.buffer(), stride, h);
        if bg.a() < 255 {
            canvas = canvas.layer();
            canvas.clear(area);
        }
        canvas.push_clip(area);
        canvas.fill_rect(area, bg);
        egui::render::paint(&self.ctx, &out.shapes, &mut canvas);
        self.conn.commit(&self.surface, 0, 0, w, h);

        let cursor = cursor_of(out.platform_output.cursor_icon);
        if cursor != self.cursor {
            self.cursor = cursor;
            self.conn.cursor(&self.surface, cursor);
        }
        if let Some(url) = out.platform_output.open_url
            && let Ok(child) = Command::new("/usr/bin/plasma-fox").arg(&url.url).spawn()
        {
            self.children.push(child);
        }
        for cmd in out.viewport_commands {
            match cmd {
                ViewportCommand::Close => frame.close = true,
                ViewportCommand::Title(t) if t != self.title => {
                    self.conn.set_title(&self.surface, &t);
                    self.title = t;
                }
                ViewportCommand::Minimized(true) => self.conn.action(&self.surface, wire::ACTION_MINIMIZE),
                ViewportCommand::Maximized(_) | ViewportCommand::Fullscreen(_) => self.conn.action(&self.surface, wire::ACTION_MAXIMIZE),
                ViewportCommand::StartDrag => self.conn.begin_move(&self.surface),
                ViewportCommand::InnerSize(s) => self.surface.resize(s.x as i32, s.y as i32),
                _ => {}
            }
        }
        self.children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        out.repaint_after
    }
}

/// rt (used by the theme and config code) keeps its own copy of the
/// environment, filled only for native programs; std ones hand it over here.
fn share_env_with_rt() {
    for (key, value) in std::env::vars() {
        rt::env::set_var(&key, &value);
    }
}

/// Opens a window called `app_name` and runs the app until it is closed.
pub fn run_native(app_name: &str, options: NativeOptions, app_creator: AppCreator<'_>) -> Result {
    share_env_with_rt();
    if !sys_app::load_fonts() {
        eprintln!("{app_name}: brak czcionek systemowych");
    }
    let size = options.viewport.inner_size.unwrap_or(vec2(800.0, 600.0));
    let min = options.viewport.min_inner_size.unwrap_or(vec2(240.0, 160.0));
    let title = options.viewport.title.clone().unwrap_or_else(|| app_name.to_string());
    let conn = Conn::connect(false).ok_or(Error::NoCompositor)?;
    let surface = conn.create(wire::ROLE_TOPLEVEL, size.x as i32, size.y as i32, (min.x as i32, min.y as i32)).ok_or(Error::NoCompositor)?;
    conn.set_title(&surface, &title);
    let ctx = Context::new();
    let forced_dark = (!options.follow_system_theme).then_some(options.default_theme == Theme::Dark);
    let mut runner = Runner {
        conn,
        surface,
        ctx: ctx.clone(),
        theme: SysTheme::load_personal(),
        theme_stamp: rt::config::active(sys_theme::CONFIG_NAME),
        theme_checked: 0,
        forced_dark,
        events: Vec::new(),
        mods: Modifiers::NONE,
        cursor: wire::CURSOR_ARROW,
        title,
        children: Vec::new(),
        alpha: 255,
        start: Instant::now(),
    };
    runner.apply_theme();
    let mut frame = Frame { storage: FileStorage::open(app_name), close: false, info: IntegrationInfo { cpu_usage: None } };
    let cc = CreationContext { egui_ctx: ctx.clone(), integration_info: IntegrationInfo { cpu_usage: None }, storage: Some(&frame.storage) };
    let mut app = app_creator(&cc).map_err(|e| Error::AppCreation(e.to_string()))?;
    drop(cc);

    let mut dirty = true;
    let mut next_at: Option<u64> = None;
    let clock = Instant::now();
    let now_ms = || clock.elapsed().as_millis() as u64;
    let mut last_save = now_ms();
    let mut next_tick = 0;
    loop {
        let now = now_ms();
        let tick = app.tick_interval().map(|d| (d.as_millis() as u64).max(1));
        if let Some(interval) = tick.filter(|_| now >= next_tick) {
            next_tick = now + interval;
            app.tick(&runner.ctx);
            dirty |= runner.ctx.has_requested_repaint();
        }
        if next_at.is_some_and(|t| now >= t) {
            dirty = true;
            next_at = None;
        }
        if dirty {
            dirty = false;
            match runner.render(app.as_mut(), &mut frame) {
                Some(d) if d.is_zero() => dirty = true,
                Some(d) => next_at = Some(now + (d.as_millis() as u64).max(1)),
                None => {}
            }
            if frame.close {
                break;
            }
        }
        let interval = app.auto_save_interval().as_millis() as u64;
        if now >= last_save + interval.max(1000) {
            app.save(&mut frame.storage);
            frame.storage.flush();
            last_save = now;
        }
        let deadline = [next_at, tick.map(|_| next_tick)].into_iter().flatten().min();
        let wait = if dirty { FRAME_MS } else { deadline.map_or(THEME_CHECK_MS, |t| t.saturating_sub(now).clamp(1, THEME_CHECK_MS)) };
        let mut closed = false;
        for ev in runner.conn.wait(wait) {
            match runner.feed(ev) {
                Some(changed) => dirty |= changed,
                None => closed = true,
            }
        }
        if closed {
            break;
        }
        dirty |= runner.theme_changed(now_ms());
    }
    app.on_exit();
    app.save(&mut frame.storage);
    frame.storage.flush();
    runner.conn.destroy(runner.surface);
    Ok(())
}

/// Runs a closure as the whole app, like `eframe::run_simple_native`.
pub fn run_simple_native(app_name: &str, options: NativeOptions, update: impl FnMut(&Context, &mut Frame) + 'static) -> Result {
    struct Simple<F>(F);
    impl<F: FnMut(&Context, &mut Frame)> App for Simple<F> {
        fn update(&mut self, ctx: &Context, frame: &mut Frame) {
            (self.0)(ctx, frame);
        }
    }
    run_native(app_name, options, Box::new(|_| Ok(Box::new(Simple(update)))))
}
