use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vise::{Canvas, Color, Rect, Weight, text};

use super::{Action, App, AppKind, Ctx, Pointer};
use crate::input::{Key, KeyEvent};
use term::pty;
use term::vt::{self, Cell, Col, Screen};

const SIZE: u16 = 13;
const PAD: i32 = 10;
const SHELLS: [&str; 2] = ["/bin/kosh", "/bin/sh"];

const ANSI: [u32; 16] = [
    0x1d1f2b, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xc8ccd4, 0x5c6370, 0xff7b86, 0xb5e890, 0xffd88a, 0x82c4ff, 0xdf9bf0,
    0x7fd8e3, 0xffffff,
];

const ANSI_LIGHT: [u32; 16] = [
    0x2a2438, 0xc0392b, 0x2e8b3e, 0xa66a00, 0x2463c7, 0x8e44ad, 0x16808f, 0x6a6478, 0x8a8299, 0xe74c3c, 0x3aa34e, 0xc98a00, 0x3b7de0, 0xa55ec2,
    0x1f9cad, 0x1d1a26,
];

fn hex(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn cube(i: u8) -> Color {
    if i >= 232 {
        let v = 8 + (i - 232) * 10;
        return Color::rgb(v, v, v);
    }
    let i = i - 16;
    let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
    Color::rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
}

struct Metrics {
    w: i32,
    h: i32,
}

pub struct Terminal {
    screen: Screen,
    session: Option<usize>,
    exited: Option<i32>,
    scroll: usize,
    blink: bool,
    metrics: Metrics,
    last_area: (i32, i32),
    user: String,
}

impl Terminal {
    pub fn new(ctx: &Ctx) -> Self {
        let metrics = Metrics {
            w: text::measure("M", SIZE, Weight::Mono).max(6),
            h: text::metrics(SIZE, Weight::Mono).height + 2,
        };
        let mut t = Terminal { screen: Screen::new(80, 24), session: None, exited: None, scroll: 0, blink: true, metrics, last_area: (0, 0), user: ctx.prefs.user.clone() };
        t.start();
        t
    }

    fn start(&mut self) {
        self.exited = None;
        let Some(id) = pty::create(self.screen.cols as u16, self.screen.rows as u16) else {
            self.screen.feed("\x1b[31mloom: schemat pty jest niedostępny\x1b[0m\r\n".as_bytes());
            self.exited = Some(-1);
            return;
        };
        self.session = Some(id);
        let Some((path, image)) = SHELLS.iter().find_map(|p| rt::fs::read(p).ok().map(|b| (*p, b))) else {
            self.screen.feed("\x1b[31mloom: nie znaleziono powłoki /bin/kosh\x1b[0m\r\n".as_bytes());
            pty::close(id);
            self.session = None;
            self.exited = Some(-1);
            return;
        };
        let env = ["PATH=/bin:/usr/bin", "HOME=/home", "PWD=/home", "TERM=xterm-256color", "COLORTERM=truecolor", "SHELL=/bin/kosh", "LANG=pl_PL.UTF-8"];
        let user_env = format!("USER={}", self.user);
        let mut all: Vec<&str> = env.to_vec();
        all.push(&user_env);
        if let Err(e) = pty::spawn(id, &image, &[path], &all) {
            self.screen.feed(format!("\x1b[31mloom: nie można uruchomić {path}: {}\x1b[0m\r\n", e.message()).as_bytes());
            pty::close(id);
            self.session = None;
            self.exited = Some(-1);
        }
    }

    fn pump(&mut self) -> bool {
        let Some(id) = self.session else { return false };
        let out = pty::take_output(id);
        let mut changed = false;
        if !out.is_empty() {
            self.screen.feed(&out);
            self.scroll = 0;
            changed = true;
        }
        if !self.screen.replies.is_empty() {
            let r = core::mem::take(&mut self.screen.replies);
            pty::inject(id, &r);
        }
        if let Some(code) = pty::exit_code(id) {
            let rest = pty::take_output(id);
            self.screen.feed(&rest);
            pty::close(id);
            self.session = None;
            self.exited = Some(code);
            let msg = format!("\r\n\x1b[2m[sesja zakończona, kod {code} — Enter otwiera nową]\x1b[0m");
            self.screen.feed(msg.as_bytes());
            changed = true;
        }
        changed
    }

    fn send(&mut self, data: &[u8]) {
        if let Some(id) = self.session {
            pty::input(id, data);
        }
    }

    fn resolve(&self, col: Col, fg: bool, ctx: &Ctx, bold: bool) -> Option<Color> {
        let p = ctx.theme.palette;
        let table = if p.dark { &ANSI } else { &ANSI_LIGHT };
        match col {
            Col::Default => fg.then_some(p.text),
            Col::Idx(i) if i < 8 && bold && fg => Some(hex(table[i as usize + 8])),
            Col::Idx(i) if i < 16 => Some(hex(table[i as usize])),
            Col::Idx(i) => Some(cube(i)),
            Col::Rgb(r, g, b) => Some(Color::rgb(r, g, b)),
        }
    }

    fn row(&self, y: usize) -> &[Cell] {
        let sb = self.screen.scrollback.len();
        let offset = self.scroll.min(sb);
        if y < offset {
            &self.screen.scrollback[sb - offset + y]
        } else {
            self.screen.row(y - offset)
        }
    }

    fn draw_row(&self, c: &mut Canvas, cells: &[Cell], x0: i32, y: i32, ctx: &Ctx) {
        let (cw, ch) = (self.metrics.w, self.metrics.h);
        let mut x = 0usize;
        while x < cells.len() {
            let cell = cells[x];
            let reverse = cell.attr & vt::REVERSE != 0;
            let bg = if reverse { self.resolve(cell.fg, true, ctx, false) } else { self.resolve(cell.bg, false, ctx, false) };
            let mut end = x + 1;
            while end < cells.len() && cells[end].bg == cell.bg && cells[end].fg == cell.fg && cells[end].attr & vt::REVERSE == cell.attr & vt::REVERSE {
                end += 1;
            }
            if let Some(bg) = bg {
                c.fill_rect(Rect::new(x0 + x as i32 * cw, y, (end - x) as i32 * cw, ch), bg);
            }
            x = end;
        }
        let mut buf = [0u8; 4];
        for (i, cell) in cells.iter().enumerate() {
            let bold = cell.attr & vt::BOLD != 0;
            let reverse = cell.attr & vt::REVERSE != 0;
            let mut fg = if reverse {
                self.resolve(cell.bg, false, ctx, false).unwrap_or(ctx.theme.palette.terminal_bg)
            } else {
                self.resolve(cell.fg, true, ctx, bold).unwrap_or(ctx.theme.palette.text)
            };
            if cell.attr & vt::DIM != 0 {
                fg = fg.with_alpha(150);
            }
            let cx = x0 + i as i32 * cw;
            if cell.ch != ' ' {
                let s = cell.ch.encode_utf8(&mut buf);
                c.text(cx, y + 1, s, SIZE, if bold { Weight::MonoBold } else { Weight::Mono }, fg);
            }
            if cell.attr & vt::UNDERLINE != 0 {
                c.fill_rect(Rect::new(cx, y + ch - 2, cw, 1), fg);
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if let Some(id) = self.session.take() {
            pty::close(id);
        }
    }
}

impl App for Terminal {
    fn kind(&self) -> AppKind {
        AppKind::Terminal
    }

    fn title(&self) -> String {
        match &self.screen.title {
            Some(t) if !t.is_empty() => t.clone(),
            _ => String::from(AppKind::Terminal.name()),
        }
    }

    fn default_size(&self) -> (i32, i32) {
        (82 * self.metrics.w + 2 * PAD, 26 * self.metrics.h + 2 * PAD)
    }

    fn tick_interval(&self) -> Option<u64> {
        Some(530)
    }

    fn tick(&mut self, ctx: &mut Ctx) -> bool {
        let on = (ctx.now / 530).is_multiple_of(2);
        let changed = on != self.blink && ctx.focused;
        self.blink = on;
        self.poll(ctx) || changed
    }

    fn poll(&mut self, ctx: &mut Ctx) -> bool {
        let was_running = self.exited.is_none();
        let changed = self.pump();
        if was_running && self.exited == Some(0) {
            ctx.act(Action::CloseSelf);
        }
        changed
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        let t = ctx.theme;
        let bg = t.palette.terminal_bg.with_alpha((t.opacity as u32 * 230 / 100).min(245) as u8);
        c.fill_rect(area, bg);
        let inner = area.inset(PAD);
        let cols = (inner.w / self.metrics.w).max(10) as usize;
        let rows = (inner.h / self.metrics.h).max(3) as usize;
        if (inner.w, inner.h) != self.last_area {
            self.last_area = (inner.w, inner.h);
            if cols != self.screen.cols || rows != self.screen.rows {
                self.screen.resize(cols, rows);
                if let Some(id) = self.session {
                    pty::resize(id, cols as u16, rows as u16);
                }
            }
        }
        let rows = self.screen.rows;
        c.clipped(inner, |c| {
            for y in 0..rows {
                let cells = self.row(y);
                self.draw_row(c, cells, inner.x, inner.y + y as i32 * self.metrics.h, ctx);
            }
            if self.scroll == 0 && self.screen.cursor_visible && self.exited.is_none() {
                let cx = inner.x + self.screen.x as i32 * self.metrics.w;
                let cy = inner.y + self.screen.y as i32 * self.metrics.h;
                let accent = t.accent.lighten(40);
                if ctx.focused && self.blink {
                    c.fill_rect(Rect::new(cx, cy, self.metrics.w, self.metrics.h), accent.with_alpha(200));
                    let cell = self.screen.row(self.screen.y)[self.screen.x.min(self.screen.cols - 1)];
                    if cell.ch != ' ' {
                        let mut buf = [0u8; 4];
                        c.text(cx, cy + 1, cell.ch.encode_utf8(&mut buf), SIZE, Weight::Mono, t.palette.terminal_bg);
                    }
                } else if !ctx.focused {
                    c.fill_rect(Rect::new(cx, cy, self.metrics.w, 1), accent);
                    c.fill_rect(Rect::new(cx, cy + self.metrics.h - 1, self.metrics.w, 1), accent);
                    c.fill_rect(Rect::new(cx, cy, 1, self.metrics.h), accent);
                    c.fill_rect(Rect::new(cx + self.metrics.w - 1, cy, 1, self.metrics.h), accent);
                }
            }
            if self.scroll > 0 {
                let label = format!("↑ {}", self.scroll);
                let w = text::measure(&label, 11, Weight::Medium) + 16;
                let r = Rect::new(inner.right() - w, inner.y, w, 20);
                c.fill_rect(r, t.accent.with_alpha(200));
                c.text(r.x + 8, r.y + 3, &label, 11, Weight::Medium, Color::rgb(255, 255, 255));
            }
        });
    }

    fn pointer(&mut self, ev: Pointer, _area: Rect, _ctx: &mut Ctx) -> bool {
        if let Pointer::Scroll { dy, .. } = ev {
            if self.screen.alternate() {
                let seq: &[u8] = if dy > 0 { b"\x1b[A\x1b[A\x1b[A" } else { b"\x1b[B\x1b[B\x1b[B" };
                self.send(seq);
                return false;
            }
            let max = self.screen.scrollback.len();
            let s = (self.scroll as i32 + dy * 3).clamp(0, max as i32) as usize;
            let changed = s != self.scroll;
            self.scroll = s;
            return changed;
        }
        false
    }

    fn key(&mut self, ev: &KeyEvent, _ctx: &mut Ctx) -> bool {
        if !ev.pressed {
            return false;
        }
        self.blink = true;
        let m = ev.mods;
        if m.shift && matches!(ev.key, Key::PageUp | Key::PageDown) && !self.screen.alternate() {
            let page = self.screen.rows.saturating_sub(1);
            self.scroll = if ev.key == Key::PageUp { (self.scroll + page).min(self.screen.scrollback.len()) } else { self.scroll.saturating_sub(page) };
            return true;
        }
        if self.exited.is_some() {
            if ev.key == Key::Enter {
                self.screen.feed(b"\r\n");
                self.start();
            }
            return true;
        }
        let Some(bytes) = term::keys::encode(ev, self.screen.app_cursor) else { return false };
        self.scroll = 0;
        self.send(&bytes);
        self.pump();
        true
    }

    fn menus(&self) -> &'static [&'static str] {
        &["Terminal", "Edycja", "Widok", "Okno"]
    }
}
