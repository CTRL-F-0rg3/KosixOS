use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vise::{Canvas, Rect, Weight, vise};

use super::{Action, App, AppKind, Ctx, Pointer};
use crate::input::{Key, KeyEvent};
use crate::storage;

const SIZE: u16 = 14;
const LINE_H: i32 = 22;
const GUTTER: i32 = 46;
const HEADER: i32 = 34;

pub struct Notes {
    path: Option<String>,
    lines: Vec<String>,
    line: usize,
    col: usize,
    scroll: i32,
    dirty: bool,
    blink: bool,
    view: Rect,
}

impl Notes {
    pub fn new(path: Option<&str>, ctx: &Ctx) -> Self {
        let text = match path {
            Some(p) => match ctx.storage.read(p) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).replace('\r', ""),
                Err(rt::fs::Error::NotFound) => String::new(),
                Err(e) => format!("Nie udało się odczytać {p}: {}", e.message()),
            },
            None => String::from("Nowa notatka\n\nZacznij pisać…"),
        };
        let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
        if lines.len() > 1 && lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        if lines.is_empty() {
            lines = vec![String::new()];
        }
        Notes { path: path.map(String::from), lines, line: 0, col: 0, scroll: 0, dirty: false, blink: true, view: Rect::default() }
    }

    fn untitled() -> String {
        (1..)
            .map(|i| if i == 1 { String::from("/home/Dokumenty/notatka.txt") } else { format!("/home/Dokumenty/notatka-{i}.txt") })
            .find(|p| !rt::fs::exists(p))
            .unwrap_or_default()
    }

    fn save(&mut self, ctx: &mut Ctx) {
        let path = self.path.clone().unwrap_or_else(Self::untitled);
        let mut text = self.lines.join("\n");
        text.push('\n');
        match ctx.storage.write(&path, text.as_bytes()) {
            Ok(()) => {
                self.dirty = false;
                ctx.act(Action::Notify(format!("Zapisano {}", storage::file_name(&path))));
                self.path = Some(path);
            }
            Err(e) => ctx.act(Action::Notify(format!("Nie zapisano {}: {}", storage::file_name(&path), e.message()))),
        }
    }

    fn text_area(area: Rect) -> Rect {
        Rect::new(area.x + GUTTER, area.y + HEADER + 6, area.w - GUTTER - 14, area.h - HEADER - 12)
    }

    fn clamp_col(&mut self) {
        let l = &self.lines[self.line];
        self.col = self.col.min(l.len());
        while !l.is_char_boundary(self.col) {
            self.col -= 1;
        }
    }

    fn ensure_visible(&mut self, area: Rect) {
        let ta = Self::text_area(area);
        let y = self.line as i32 * LINE_H;
        if y < self.scroll {
            self.scroll = y;
        } else if y + LINE_H > self.scroll + ta.h {
            self.scroll = y + LINE_H - ta.h;
        }
    }

    fn file_name(&self) -> &str {
        self.path.as_deref().map(storage::file_name).unwrap_or("bez tytułu")
    }
}

impl App for Notes {
    fn kind(&self) -> AppKind {
        AppKind::Notes
    }

    fn title(&self) -> String {
        format!("{}{} — Notatnik", if self.dirty { "• " } else { "" }, self.file_name())
    }

    fn default_size(&self) -> (i32, i32) {
        (560, 420)
    }

    fn tick_interval(&self) -> Option<u64> {
        Some(530)
    }

    fn tick(&mut self, ctx: &mut Ctx) -> bool {
        let on = (ctx.now / 530).is_multiple_of(2);
        let changed = on != self.blink && ctx.focused;
        self.blink = on;
        changed
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        self.view = area;
        let t = ctx.theme;
        let p = t.palette;
        let ta = Self::text_area(area);
        let header = Rect::new(area.x, area.y, area.w, HEADER);
        let info = format!(
            "{}  ·  wiersz {}, kolumna {}  ·  {}",
            self.path.as_deref().unwrap_or("nowy dokument"),
            self.line + 1,
            self.lines[self.line][..self.col].chars().count() + 1,
            match (self.dirty, self.path.is_some()) {
                (true, _) => "niezapisane zmiany · Ctrl+S zapisuje",
                (false, true) => "zapisano na dysku",
                (false, false) => "w pamięci · Ctrl+S zapisuje",
            }
        );
        vise! { c =>
            rect(Rect::new(header.x, header.bottom() - 1, header.w, 1)) { fill: p.border.fade(150); }
            text(&info) { at: area.x + 14, area.y + 9; size: 11; color: p.text_faint; max_width: area.w - 28; }
            rect(Rect::new(area.x, ta.y - 6, GUTTER - 8, area.bottom() - ta.y + 6)) { radii: 0, 0, 0, t.radius; fill: p.surface; }
        }
        let first = (self.scroll / LINE_H).max(0) as usize;
        let visible = (ta.h / LINE_H + 2) as usize;
        let caret = ctx.focused && self.blink;
        c.clipped(Rect::new(area.x, ta.y, area.w, ta.h), |c| {
            for i in first..(first + visible).min(self.lines.len()) {
                let y = ta.y + i as i32 * LINE_H - self.scroll;
                let num = format!("{}", i + 1);
                let current = i == self.line;
                vise! { c =>
                    if current {
                        rect(Rect::new(ta.x - 6, y, ta.w + 6, LINE_H)) { radius: 4; fill: p.surface; }
                    }
                    text(&num) { inside: Rect::new(area.x, y, GUTTER - 16, LINE_H); align: right; size: 11; color: if current { t.accent.lighten(40) } else { p.text_faint }; }
                    text(&self.lines[i]) { at: ta.x, y + 2; size: SIZE; color: p.text; }
                    if current && caret {
                        rect(Rect::new(ta.x + vise::text::measure(&self.lines[i][..self.col], SIZE, Weight::Regular), y + 3, 2, LINE_H - 6)) { radius: 1; fill: t.accent.lighten(30); }
                    }
                }
            }
        });
        crate::ui::scrollbar(c, ta, self.scroll, self.lines.len() as i32 * LINE_H, t);
    }

    fn pointer(&mut self, ev: Pointer, area: Rect, _ctx: &mut Ctx) -> bool {
        let ta = Self::text_area(area);
        match ev {
            Pointer::Down { x, y, .. } if ta.contains(x, y) => {
                self.line = (((y - ta.y + self.scroll) / LINE_H).max(0) as usize).min(self.lines.len() - 1);
                let l = &self.lines[self.line];
                let mut best = l.len();
                for (i, _) in l.char_indices() {
                    if ta.x + vise::text::measure(&l[..i], SIZE, Weight::Regular) + 3 > x {
                        best = i;
                        break;
                    }
                }
                self.col = best;
                self.clamp_col();
                self.blink = true;
                true
            }
            Pointer::Scroll { dy, .. } => {
                let max = (self.lines.len() as i32 * LINE_H - ta.h).max(0);
                let s = (self.scroll + dy * LINE_H * 3).clamp(0, max);
                let changed = s != self.scroll;
                self.scroll = s;
                changed
            }
            _ => false,
        }
    }

    fn key(&mut self, ev: &KeyEvent, ctx: &mut Ctx) -> bool {
        if !ev.pressed {
            return false;
        }
        self.blink = true;
        if ev.mods.ctrl && ev.key == Key::Char('s') {
            self.save(ctx);
            return true;
        }
        if let Some(ch) = ev.text {
            self.lines[self.line].insert(self.col, ch);
            self.col += ch.len_utf8();
            self.dirty = true;
            return true;
        }
        match ev.key {
            Key::Enter => {
                let rest = self.lines[self.line].split_off(self.col);
                self.lines.insert(self.line + 1, rest);
                self.line += 1;
                self.col = 0;
                self.dirty = true;
            }
            Key::Backspace => {
                if self.col > 0 {
                    let prev = self.lines[self.line][..self.col].chars().next_back().map(|c| c.len_utf8()).unwrap_or(1);
                    self.col -= prev;
                    self.lines[self.line].remove(self.col);
                } else if self.line > 0 {
                    let cur = self.lines.remove(self.line);
                    self.line -= 1;
                    self.col = self.lines[self.line].len();
                    self.lines[self.line].push_str(&cur);
                }
                self.dirty = true;
            }
            Key::Delete => {
                if self.col < self.lines[self.line].len() {
                    self.lines[self.line].remove(self.col);
                } else if self.line + 1 < self.lines.len() {
                    let next = self.lines.remove(self.line + 1);
                    self.lines[self.line].push_str(&next);
                }
                self.dirty = true;
            }
            Key::Tab => {
                self.lines[self.line].insert_str(self.col, "    ");
                self.col += 4;
                self.dirty = true;
            }
            Key::Left => {
                if self.col > 0 {
                    self.col -= self.lines[self.line][..self.col].chars().next_back().map(|c| c.len_utf8()).unwrap_or(1);
                } else if self.line > 0 {
                    self.line -= 1;
                    self.col = self.lines[self.line].len();
                }
            }
            Key::Right => {
                let l = &self.lines[self.line];
                if self.col < l.len() {
                    self.col += l[self.col..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                } else if self.line + 1 < self.lines.len() {
                    self.line += 1;
                    self.col = 0;
                }
            }
            Key::Up if self.line > 0 => {
                self.line -= 1;
                self.clamp_col();
            }
            Key::Down if self.line + 1 < self.lines.len() => {
                self.line += 1;
                self.clamp_col();
            }
            Key::Home => self.col = 0,
            Key::End => self.col = self.lines[self.line].len(),
            Key::PageUp => {
                self.line = self.line.saturating_sub(15);
                self.clamp_col();
            }
            Key::PageDown => {
                self.line = (self.line + 15).min(self.lines.len() - 1);
                self.clamp_col();
            }
            _ => return false,
        }
        self.ensure_visible(self.view);
        true
    }
}
