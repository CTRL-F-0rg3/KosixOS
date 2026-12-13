#![no_std]

extern crate alloc;

use alloc::string::String;

use sys_theme::Theme;
use sys_widgets::{Input, Ui, UiState};
use vise::{Canvas, Rect};
use wire::{Conn, Event, Key, Surface};

pub use sys_theme;
pub use sys_widgets;
pub use vise;
pub use wire;

pub const THEME_PATH: &str = "/etc/sys/theme.conf";
const FONT_DIR: &str = "/usr/share/fonts";
const FRAME_MS: u64 = 16;

pub struct Frame<'a> {
    pub keys: &'a [Key],
    pub now_ms: u64,
    pub width: i32,
    pub height: i32,
}

pub enum Control {
    Continue,
    Redraw,
    Quit,
}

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
}

pub struct Window {
    pub conn: Conn,
    pub surface: Surface,
    pub theme: Theme,
    input: Input,
    state: UiState,
    title: String,
    cursor: u64,
}

impl Window {
    pub fn open(title: &str, w: i32, h: i32, min: (i32, i32)) -> Option<Window> {
        let conn = Conn::connect(false)?;
        let surface = conn.create(wire::ROLE_TOPLEVEL, w, h, min)?;
        conn.set_title(&surface, title);
        Some(Window { conn, surface, theme: Theme::load(THEME_PATH), input: Input::default(), state: UiState::default(), title: title.into(), cursor: wire::CURSOR_ARROW })
    }

    fn render(&mut self, app: &mut dyn App) -> (bool, Control) {
        let (w, h) = (self.surface.w, self.surface.h);
        let keys = self.input.keys.clone();
        let frame = Frame { keys: &keys, now_ms: rt::time::now_ms(), width: w, height: h };
        let area = Rect::new(0, 0, w, h);
        let stride = self.surface.stride as i32;
        let mut canvas = Canvas::new(self.surface.buffer(), stride, h);
        canvas.push_clip(area);
        canvas.fill_rect(area, self.theme.palette.background);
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

    pub fn run(mut self, app: &mut dyn App) {
        let mut dirty = true;
        let mut settle = false;
        loop {
            if dirty {
                let (again, control) = self.render(app);
                dirty = again || settle || matches!(control, Control::Redraw);
                settle = false;
                if matches!(control, Control::Quit) {
                    break;
                }
            }
            let wait = if dirty { FRAME_MS } else { app.idle_ms().max(1) };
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
                        self.theme = Theme::load(THEME_PATH);
                        dirty = true;
                    }
                    ref e => {
                        let fed = self.input.feed(e);
                        dirty |= fed;
                        settle |= fed;
                    }
                }
            }
            match app.tick(rt::time::now_ms()) {
                Control::Redraw => dirty = true,
                Control::Quit => break,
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
