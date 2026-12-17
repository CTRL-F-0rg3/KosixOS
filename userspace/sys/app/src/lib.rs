//! The application skeleton of KosixOS: implement [`App`] and call [`run`]
//! to get a window with the system theme, fonts, input, decorations and
//! transparency.

#![no_std]

extern crate alloc;

use alloc::string::String;

use sys_theme::Theme;
use sys_widgets::icons::Icon;
use sys_widgets::{Input, Ui, UiState, child, id};
use vise::{Align, Canvas, Rect, Weight};
use wire::{Conn, Event, Key, Surface, WindowStyle};

pub use sys_theme;
pub use sys_widgets;
pub use vise;
pub use wire;

const FONT_DIR: &str = "/usr/share/fonts";
const FRAME_MS: u64 = 16;

pub struct Frame<'a> {
    pub keys: &'a [Key],
    pub now_ms: u64,
    pub width: i32,
    pub height: i32,
    pub screen: (i32, i32),
}

pub enum Control {
    Continue,
    Redraw,
    Quit,
    Window(WindowRequest),
}

/// What a title bar drawn by the application asks the compositor for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowRequest {
    Move,
    Minimize,
    Maximize,
    Close,
}

pub const TITLE_BAR_H: i32 = 38;

pub trait App {
    fn title(&self) -> String;

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control;

    /// Background work between frames; `Redraw` asks for a new frame.
    fn tick(&mut self, _now_ms: u64) -> Control {
        Control::Continue
    }

    /// Longest sleep between ticks while nothing happens.
    fn idle_ms(&self) -> u64 {
        1000
    }

    fn raw_pixels(&mut self, _canvas: &mut Canvas, _area: Rect) {}

    /// Decoration and opacity this window asks for; the environment may override it.
    fn style(&self) -> WindowStyle {
        WindowStyle::default()
    }
}

/// A title bar for windows with `Decoration::Client`: drag to move,
/// double click to maximize, buttons on the right.
pub fn title_bar(ui: &mut Ui, area: Rect, title: &str) -> Option<WindowRequest> {
    let p = ui.theme.palette;
    let bar = Rect::new(area.x, area.y, area.w, TITLE_BAR_H);
    ui.canvas.fill_rect(bar, p.surface_alt.with_alpha(p.surface_alt.a().min(ui.theme.app_alpha)));
    ui.text(bar.inset_x(16), title, ui.theme.metrics.font, Weight::Medium, p.text, Align::Left);
    let buttons = [(Icon::Close, WindowRequest::Close), (Icon::Maximize, WindowRequest::Maximize), (Icon::Minimize, WindowRequest::Minimize)];
    let mut request = None;
    for (i, (icon, action)) in buttons.into_iter().enumerate() {
        let r = Rect::new(bar.right() - 6 - (i as i32 + 1) * 34, bar.y + 4, 30, 30);
        if ui.icon_button(child(id("titlebar.button"), i), r, icon).clicked {
            request = Some(action);
        }
    }
    let drag = ui.interact(id("titlebar"), Rect::new(bar.x, bar.y, bar.w - 6 - 3 * 34, bar.h));
    if drag.double {
        request = Some(WindowRequest::Maximize);
    } else if drag.pressed {
        request = Some(WindowRequest::Move);
    }
    request
}

pub struct Window {
    pub conn: Conn,
    pub surface: Surface,
    pub theme: Theme,
    input: Input,
    state: UiState,
    title: String,
    cursor: u64,
    style: Option<WindowStyle>,
    theme_stamp: Option<(String, u64)>,
    theme_checked: u64,
}

const THEME_CHECK_MS: u64 = 2000;

impl Window {
    pub fn open(title: &str, w: i32, h: i32, min: (i32, i32)) -> Option<Window> {
        let conn = Conn::connect(false)?;
        let surface = conn.create(wire::ROLE_TOPLEVEL, w, h, min)?;
        conn.set_title(&surface, title);
        Some(Window { conn, surface, theme: Theme::load_personal(), input: Input::default(), state: UiState::default(), title: title.into(), cursor: wire::CURSOR_ARROW, style: None, theme_stamp: rt::config::active(sys_theme::CONFIG_NAME), theme_checked: 0 })
    }

    fn render(&mut self, app: &mut dyn App) -> (bool, Control) {
        let (w, h) = (self.surface.w, self.surface.h);
        let keys = self.input.keys.clone();
        let frame = Frame { keys: &keys, now_ms: rt::time::now_ms(), width: w, height: h, screen: (self.conn.width as i32, self.conn.height as i32) };
        let area = Rect::new(0, 0, w, h);
        let stride = self.surface.stride as i32;
        self.apply_style(app.style());
        let translucent = self.theme.app_alpha < 255;
        let mut canvas = Canvas::new(self.surface.buffer(), stride, h);
        if translucent {
            canvas = canvas.layer();
            canvas.clear(area);
        }
        canvas.push_clip(area);
        canvas.fill_rect(area, self.theme.palette.background.with_alpha(self.theme.app_alpha));
        app.raw_pixels(&mut canvas, area);
        let mut ui = Ui::new(&mut canvas, &self.theme, &self.input, &mut self.state);
        let control = app.draw(&mut ui, area, &frame);
        let hover_changed = ui.finish();
        self.conn.commit(&self.surface, 0, 0, w, h);
        self.input.end_frame();
        let cursor = self.state.cursor();
        if cursor != self.cursor {
            self.cursor = cursor;
            self.conn.cursor(&self.surface, cursor);
        }
        let title = app.title();
        if title != self.title {
            self.conn.set_title(&self.surface, &title);
            self.title = title;
        }
        (hover_changed || self.state.busy(), control)
    }

    fn apply_style(&mut self, mut style: WindowStyle) {
        if self.theme.app_alpha < 255 {
            style.flags |= wire::STYLE_BLUR_BEHIND;
        }
        if self.style != Some(style) {
            self.style = Some(style);
            self.conn.style(&self.surface, style);
        }
    }

    /// Follows theme changes made in Settings while the app is open.
    fn theme_changed(&mut self, now: u64) -> bool {
        if now < self.theme_checked + THEME_CHECK_MS {
            return false;
        }
        self.theme_checked = now;
        let stamp = rt::config::active(sys_theme::CONFIG_NAME);
        if stamp == self.theme_stamp {
            return false;
        }
        self.theme_stamp = stamp;
        self.theme = Theme::load_personal();
        true
    }

    fn request(&self, request: WindowRequest) {
        match request {
            WindowRequest::Move => self.conn.begin_move(&self.surface),
            WindowRequest::Minimize => self.conn.action(&self.surface, wire::ACTION_MINIMIZE),
            WindowRequest::Maximize => self.conn.action(&self.surface, wire::ACTION_MAXIMIZE),
            WindowRequest::Close => self.conn.action(&self.surface, wire::ACTION_CLOSE),
        }
    }

    pub fn run(mut self, app: &mut dyn App) {
        let mut dirty = true;
        let mut settle = false;
        loop {
            if dirty {
                let (again, control) = self.render(app);
                dirty = again || settle || matches!(control, Control::Redraw);
                settle = false;
                match control {
                    Control::Quit => break,
                    Control::Window(request) => self.request(request),
                    _ => {}
                }
            }
            let wait = if dirty { FRAME_MS } else { app.idle_ms().clamp(1, THEME_CHECK_MS) };
            for event in self.conn.wait(wait) {
                match event {
                    Event::Configure { w, h, .. } if w > 0 && h > 0 && (w, h) != (self.surface.w, self.surface.h) => {
                        self.surface.resize(w, h);
                        dirty = true;
                    }
                    Event::Close { .. } => {
                        self.conn.destroy(self.surface);
                        return;
                    }
                    Event::State(_) => {
                        self.theme = Theme::load_personal();
                        dirty = true;
                    }
                    ref e => {
                        let fed = self.input.feed(e);
                        dirty |= fed;
                        settle |= fed;
                    }
                }
            }
            dirty |= self.theme_changed(rt::time::now_ms());
            match app.tick(rt::time::now_ms()) {
                Control::Redraw => dirty = true,
                Control::Quit => break,
                Control::Window(request) => self.request(request),
                Control::Continue => {}
            }
        }
        self.conn.destroy(self.surface);
    }
}

fn font(name: &str) -> &'static [u8] {
    let path = alloc::format!("{FONT_DIR}/{name}.ttf");
    rt::fs::read(&path).map_or(&[], |bytes| alloc::vec::Vec::leak(bytes))
}

/// Loads the system fonts from disk once per process.
pub fn load_fonts() -> bool {
    let ui = vise::text::install(font("NotoSans-Regular"), font("NotoSans-Medium"), font("NotoSans-Bold"));
    let mono = vise::text::install_mono(font("NotoSansMono-Regular"), font("NotoSansMono-Bold"));
    vise::text::install_fallback(rt::i18n::cjk_font);
    ui && mono
}

/// Opens a window and runs `app` until the user closes it.
pub fn run(app: &mut dyn App, w: i32, h: i32) {
    if !load_fonts() {
        rt::println!("{}: brak czcionek w {FONT_DIR}", app.title());
    }
    match Window::open(&app.title(), w, h, (360, 260)) {
        Some(window) => window.run(app),
        None => rt::println!("{}: brak połączenia z kompozytorem", app.title()),
    }
}
