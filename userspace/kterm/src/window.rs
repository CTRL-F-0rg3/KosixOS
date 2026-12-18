use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use term::keys::{Key, KeyEvent, Mods, encode};
use term::pty;
use term::render::{Renderer, Selection, View, visible_row};
use term::vt::Screen;
use wire::{Conn, Pointer, Surface};

const SHELLS: [&str; 2] = ["/bin/kosh", "/bin/sh"];
const TERMINAL_ENV: [&str; 2] = ["TERM=xterm-256color", "COLORTERM=truecolor"];

/// The session environment kterm was started with, plus terminal variables.
fn shell_env() -> Vec<String> {
    let mut env: Vec<String> = rt::env::block().into_iter().filter(|e| !e.starts_with("TERM=") && !e.starts_with("COLORTERM=")).collect();
    env.extend(TERMINAL_ENV.iter().map(|e| String::from(*e)));
    if let Some(home) = rt::env::var("HOME") {
        env.retain(|e| !e.starts_with("PWD="));
        env.push(format!("PWD={home}"));
    }
    env
}
const DEFAULT_TITLE: &str = "Terminal";
const FONT_SIZE: u16 = 14;
const SCROLL_LINES: isize = 3;
const BUTTON_LEFT: u8 = 0;
const BUTTON_MIDDLE: u8 = 2;

pub enum Command {
    None,
    NewWindow,
    Copy(String),
    Paste,
}

pub struct Window {
    pub surface: Surface,
    screen: Screen,
    renderer: Renderer,
    session: Option<usize>,
    scroll: usize,
    selection: Option<Selection>,
    selecting: bool,
    changed: bool,
    title: String,
}

fn key_event(k: &wire::Key) -> KeyEvent {
    let m = k.mods;
    let mods = Mods {
        shift: m & wire::MOD_SHIFT != 0,
        ctrl: m & wire::MOD_CTRL != 0,
        alt: m & wire::MOD_ALT != 0,
        altgr: m & wire::MOD_ALTGR != 0,
        logo: m & wire::MOD_LOGO != 0,
        caps: m & wire::MOD_CAPS != 0,
    };
    KeyEvent { key: Key::from_usage(k.usage), usage: k.usage, pressed: k.pressed, repeat: k.repeat, text: k.text, mods }
}

impl Window {
    /// `command` runs through the shell instead of an interactive session.
    pub fn open(conn: &Conn, w: i32, h: i32, command: Option<&str>) -> Option<Window> {
        let surface = conn.create(wire::ROLE_TOPLEVEL, w, h, (320, 200))?;
        conn.set_title(&surface, DEFAULT_TITLE);
        let renderer = Renderer::new(w as usize, h as usize, FONT_SIZE);
        let (cols, rows) = renderer.grid();
        let mut window = Window {
            surface,
            screen: Screen::new(cols, rows),
            renderer,
            session: None,
            scroll: 0,
            selection: None,
            selecting: false,
            changed: true,
            title: String::from(DEFAULT_TITLE),
        };
        window.start_shell(command);
        Some(window)
    }

    fn report(&mut self, message: &str) {
        self.screen.feed(format!("\x1b[31m{message}\x1b[0m\r\n").as_bytes());
        self.changed = true;
    }

    fn start_shell(&mut self, command: Option<&str>) {
        let (cols, rows) = self.renderer.grid();
        let Some(id) = pty::create(cols as u16, rows as u16) else {
            self.report("kterm: schemat pty jest niedostępny");
            return;
        };
        let preferred = rt::env::var("SHELL").filter(|s| !s.is_empty());
        let Some((path, image)) = preferred.iter().copied().chain(SHELLS).find_map(|p| rt::fs::read(p).ok().map(|b| (p, b))) else {
            pty::close(id);
            self.report("kterm: nie znaleziono powłoki /bin/kosh");
            return;
        };
        let env = shell_env();
        let env: Vec<&str> = env.iter().map(String::as_str).collect();
        let args: Vec<&str> = match command {
            Some(c) => alloc::vec![path, "-c", c],
            None => alloc::vec![path],
        };
        match pty::spawn(id, &image, &args, &env) {
            Ok(_) => self.session = Some(id),
            Err(e) => {
                pty::close(id);
                self.report(&format!("kterm: nie można uruchomić {path}: {}", e.message()));
            }
        }
    }

    pub fn close(self, conn: &Conn) {
        if let Some(id) = self.session {
            pty::close(id);
        }
        conn.destroy(self.surface);
    }

    pub fn configure(&mut self, w: i32, h: i32) {
        if (w, h) == (self.surface.w, self.surface.h) || w <= 0 || h <= 0 {
            return;
        }
        self.surface.resize(w, h);
        self.renderer.resize(w as usize, h as usize);
        self.apply_grid();
    }

    fn apply_grid(&mut self) {
        let (cols, rows) = self.renderer.grid();
        self.screen.resize(cols, rows);
        if let Some(id) = self.session {
            pty::resize(id, cols as u16, rows as u16);
        }
        self.selection = None;
        self.changed = true;
    }

    fn zoom(&mut self, size: u16) {
        self.renderer.set_font_size(size);
        self.apply_grid();
    }

    fn scroll_by(&mut self, lines: isize) {
        let max = self.screen.scrollback.len() as isize;
        let next = (self.scroll as isize + lines).clamp(0, max) as usize;
        if next != self.scroll {
            self.scroll = next;
            self.changed = true;
        }
    }

    pub fn send(&mut self, data: &[u8]) {
        self.scroll = 0;
        self.selection = None;
        match self.session {
            Some(id) => pty::input(id, data),
            None => {
                self.screen.feed(b"\x1b[2J\x1b[H");
                self.start_shell(None);
            }
        }
    }

    pub fn key(&mut self, k: &wire::Key) -> Command {
        if !k.pressed {
            return Command::None;
        }
        let ev = key_event(k);
        let m = ev.mods;
        if m.ctrl && m.shift {
            match ev.key {
                Key::Char('c') | Key::Char('C') => return self.selected_text().map_or(Command::None, Command::Copy),
                Key::Char('v') | Key::Char('V') => return Command::Paste,
                Key::Char('n') | Key::Char('N') => return Command::NewWindow,
                _ => {}
            }
        }
        if m.ctrl && !m.shift {
            match ev.key {
                Key::Char('=') | Key::Char('+') => return self.zoom_command(1),
                Key::Char('-') => return self.zoom_command(-1),
                Key::Char('0') => {
                    self.zoom(FONT_SIZE);
                    return Command::None;
                }
                _ => {}
            }
        }
        if m.shift && matches!(ev.key, Key::PageUp | Key::PageDown) {
            let page = self.renderer.grid().1 as isize - 1;
            self.scroll_by(if ev.key == Key::PageUp { page } else { -page });
            return Command::None;
        }
        if let Some(bytes) = encode(&ev, self.screen.app_cursor) {
            self.send(&bytes);
        }
        Command::None
    }

    fn zoom_command(&mut self, step: i16) -> Command {
        let size = (self.renderer.font_size() as i16 + step).max(8) as u16;
        self.zoom(size);
        Command::None
    }

    pub fn pointer(&mut self, ev: Pointer) -> Command {
        match ev {
            Pointer::Down { x, y, button: BUTTON_LEFT, .. } => {
                let cell = self.renderer.cell_at(x, y);
                self.selection = Some(Selection { start: cell, end: cell });
                self.selecting = true;
                self.changed = true;
            }
            Pointer::Down { button: BUTTON_MIDDLE, .. } => return Command::Paste,
            Pointer::Move { x, y, held: true } if self.selecting => {
                let end = self.renderer.cell_at(x, y);
                if let Some(s) = self.selection.as_mut() {
                    s.end = end;
                    self.changed = true;
                }
            }
            Pointer::Up { .. } => self.selecting = false,
            Pointer::Scroll { dy, .. } => self.scroll_by(-dy as isize * SCROLL_LINES),
            _ => {}
        }
        Command::None
    }

    fn selected_text(&self) -> Option<String> {
        let s = self.selection.filter(|s| !s.is_empty())?;
        let (cols, rows) = self.renderer.grid();
        let mut out = String::new();
        for row in 0..rows.min(self.screen.rows) {
            let cells = visible_row(&self.screen, self.scroll, row);
            let line: String = (0..cols).filter(|&c| s.contains(c, row)).map(|c| cells.get(c).map_or(' ', |cell| cell.ch)).collect();
            if line.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line.trim_end());
        }
        Some(out)
    }

    pub fn poll(&mut self, conn: &Conn) {
        let Some(id) = self.session else { return };
        let output = pty::take_output(id);
        if !output.is_empty() {
            self.screen.feed(&output);
            self.scroll = 0;
            self.changed = true;
        }
        if !self.screen.replies.is_empty() {
            let replies: Vec<u8> = core::mem::take(&mut self.screen.replies);
            pty::inject(id, &replies);
        }
        if let Some(code) = pty::exit_code(id) {
            self.screen.feed(&pty::take_output(id));
            pty::close(id);
            self.session = None;
            self.screen.feed(format!("\r\n\x1b[2m[powłoka zakończona, kod {code}; dowolny klawisz uruchamia nową]\x1b[0m\r\n").as_bytes());
            self.changed = true;
        }
        let title = self.screen.title.clone().unwrap_or_else(|| String::from(DEFAULT_TITLE));
        if title != self.title {
            conn.set_title(&self.surface, &title);
            self.title = title;
        }
    }

    pub fn render(&mut self, conn: &Conn) {
        let view = View { screen: &self.screen, scroll: self.scroll, selection: self.selection, changed: self.changed };
        let stride = self.surface.stride;
        let Some((y, h)) = self.renderer.draw(view, self.surface.buffer(), stride) else { return };
        self.changed = false;
        conn.commit(&self.surface, 0, y as i32, self.surface.w, h as i32);
    }
}
