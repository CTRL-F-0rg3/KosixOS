use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use vise::Weight;
use vise::text;

use crate::vt::{self, Cell, Col, Screen};

const OPAQUE: u32 = 0xff00_0000;
pub const BACKGROUND: u32 = 0x0c0e14;
pub const FOREGROUND: u32 = 0xc8ccd4;
pub const ANSI: [u32; 16] = [
    0x1d1f2b, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xc8ccd4, 0x5c6370, 0xff7b86, 0xb5e890, 0xffd88a, 0x82c4ff, 0xdf9bf0,
    0x7fd8e3, 0xffffff,
];

struct Glyph {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    data: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

impl Selection {
    fn ordered(&self) -> ((usize, usize), (usize, usize)) {
        let key = |p: (usize, usize)| (p.1, p.0);
        if key(self.start) <= key(self.end) { (self.start, self.end) } else { (self.end, self.start) }
    }

    pub fn contains(&self, col: usize, row: usize) -> bool {
        let (a, b) = self.ordered();
        (row, col) >= (a.1, a.0) && (row, col) <= (b.1, b.0)
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

pub struct View<'a> {
    pub screen: &'a Screen,
    pub scroll: usize,
    pub selection: Option<Selection>,
    pub changed: bool,
}

pub struct Renderer {
    width: usize,
    height: usize,
    size: u16,
    cw: usize,
    ch: usize,
    ascent: i32,
    cols: usize,
    rows: usize,
    x0: usize,
    y0: usize,
    glyphs: BTreeMap<(char, bool), Glyph>,
    drawn: Vec<Vec<Cell>>,
    cursor: Option<(usize, usize)>,
    selection: Option<Selection>,
    full: bool,
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn cube(i: u8) -> u32 {
    if i >= 232 {
        let v = 8 + (i - 232) * 10;
        return rgb(v, v, v);
    }
    let i = i - 16;
    let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
    rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
}

fn color(col: Col, default: u32, bright: bool) -> u32 {
    match col {
        Col::Default => default,
        Col::Idx(i) if i < 8 && bright => ANSI[i as usize + 8],
        Col::Idx(i) if i < 16 => ANSI[i as usize],
        Col::Idx(i) => cube(i),
        Col::Rgb(r, g, b) => rgb(r, g, b),
    }
}

fn blend(bg: u32, fg: u32, a: u8) -> u32 {
    let a = a as u32;
    let mix = |s: u32| ((((fg >> s) & 0xff) * a + ((bg >> s) & 0xff) * (255 - a)) / 255) << s;
    OPAQUE | mix(16) | mix(8) | mix(0)
}

pub fn visible_row(screen: &Screen, scroll: usize, row: usize) -> &[Cell] {
    let sb = screen.scrollback.len();
    let offset = scroll.min(sb);
    if row < offset { &screen.scrollback[sb - offset + row] } else { screen.row(row - offset) }
}

impl Renderer {
    pub fn new(width: usize, height: usize, size: u16) -> Self {
        let mut r = Renderer {
            width: 0,
            height: 0,
            size,
            cw: 1,
            ch: 1,
            ascent: 0,
            cols: 1,
            rows: 1,
            x0: 0,
            y0: 0,
            glyphs: BTreeMap::new(),
            drawn: Vec::new(),
            cursor: None,
            selection: None,
            full: true,
        };
        r.set_font_size(size);
        r.resize(width, height);
        r
    }

    pub fn set_font_size(&mut self, size: u16) {
        self.size = size.clamp(8, 48);
        self.cw = text::measure("M", self.size, Weight::Mono).max(4) as usize;
        let m = text::metrics(self.size, Weight::Mono);
        self.ch = (m.height + 2).max(6) as usize;
        self.ascent = m.ascent + 1;
        self.glyphs.clear();
        self.resize(self.width, self.height);
    }

    pub fn font_size(&self) -> u16 {
        self.size
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.cols = (width / self.cw).max(1);
        self.rows = (height / self.ch).max(1);
        self.x0 = width.saturating_sub(self.cols * self.cw) / 2;
        self.y0 = height.saturating_sub(self.rows * self.ch) / 2;
        self.full = true;
    }

    pub fn grid(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    pub fn cell_at(&self, x: i32, y: i32) -> (usize, usize) {
        let col = (x.max(0) as usize).saturating_sub(self.x0) / self.cw;
        let row = (y.max(0) as usize).saturating_sub(self.y0) / self.ch;
        (col.min(self.cols - 1), row.min(self.rows - 1))
    }

    pub fn invalidate(&mut self) {
        self.full = true;
    }

    fn glyph(&mut self, c: char, bold: bool) -> &Glyph {
        let size = self.size;
        self.glyphs.entry((c, bold)).or_insert_with(|| {
            let weight = if bold { Weight::MonoBold } else { Weight::Mono };
            let mut buf = [0u8; 4];
            let mut id = None;
            text::layout(c.encode_utf8(&mut buf), size, weight, |g, _| id = Some(g));
            match id {
                Some(id) => text::with_glyph(weight, id, size, |g| Glyph {
                    left: g.left,
                    top: g.top,
                    width: g.mask.width,
                    height: g.mask.height,
                    data: g.mask.data.clone(),
                }),
                None => Glyph { left: 0, top: 0, width: 0, height: 0, data: Vec::new() },
            }
        })
    }

    fn colors(cell: Cell, inverted: bool) -> (u32, u32) {
        let bold = cell.attr & vt::BOLD != 0;
        let mut fg = color(cell.fg, FOREGROUND, bold);
        let mut bg = color(cell.bg, BACKGROUND, false);
        if (cell.attr & vt::REVERSE != 0) != inverted {
            core::mem::swap(&mut fg, &mut bg);
        }
        if cell.attr & vt::DIM != 0 {
            fg = blend(bg, fg, 150);
        }
        (fg | OPAQUE, bg | OPAQUE)
    }

    fn draw_cell(&mut self, buf: &mut [u32], stride: usize, col: usize, row: usize, cell: Cell, inverted: bool) {
        let (fg, bg) = Self::colors(cell, inverted);
        let (px, py) = (self.x0 + col * self.cw, self.y0 + row * self.ch);
        let (cw, ch) = (self.cw, self.ch);
        for y in py..py + ch {
            buf[y * stride + px..y * stride + px + cw].fill(bg);
        }
        if cell.attr & vt::UNDERLINE != 0 {
            let y = py + (self.ascent as usize + 2).min(ch - 1);
            buf[y * stride + px..y * stride + px + cw].fill(fg);
        }
        if cell.ch == ' ' || cell.ch == '\0' {
            return;
        }
        let bold = cell.attr & vt::BOLD != 0;
        let base = py as i32 + self.ascent;
        let (cell_left, cell_right, cell_top, cell_bottom) = (px as i32, (px + cw) as i32, py as i32, (py + ch) as i32);
        let g = self.glyph(cell.ch, bold);
        for gy in 0..g.height {
            let y = base + g.top + gy;
            if y < cell_top || y >= cell_bottom {
                continue;
            }
            for gx in 0..g.width {
                let x = cell_left + g.left + gx;
                if x < cell_left || x >= cell_right {
                    continue;
                }
                let a = g.data[(gy * g.width + gx) as usize];
                if a > 0 {
                    let i = y as usize * stride + x as usize;
                    buf[i] = blend(bg, fg, a);
                }
            }
        }
    }

    pub fn draw(&mut self, view: View, buf: &mut [u32], stride: usize) -> Option<(usize, usize)> {
        let screen = view.screen;
        let cursor = (view.scroll == 0 && screen.cursor_visible).then(|| (screen.x.min(self.cols - 1), screen.y));
        let selection = view.selection.filter(|s| !s.is_empty());
        let selection_moved = selection != self.selection;
        if !self.full && !view.changed && cursor == self.cursor && !selection_moved {
            return None;
        }
        if self.drawn.len() != self.rows {
            self.drawn = vec![Vec::new(); self.rows];
            self.full = true;
        }
        if self.full {
            for y in 0..self.height {
                buf[y * stride..y * stride + self.width].fill(BACKGROUND | OPAQUE);
            }
        }
        let mut span: Option<(usize, usize)> = None;
        for row in 0..self.rows.min(screen.rows) {
            let cells = visible_row(screen, view.scroll, row);
            let cursor_row = cursor.is_some_and(|p| p.1 == row) || self.cursor.is_some_and(|p| p.1 == row);
            if !self.full && !cursor_row && !selection_moved && self.drawn[row] == cells {
                continue;
            }
            for col in 0..self.cols {
                let cell = cells.get(col).copied().unwrap_or_default();
                let selected = selection.is_some_and(|s| s.contains(col, row));
                self.draw_cell(buf, stride, col, row, cell, selected != (cursor == Some((col, row))));
            }
            self.drawn[row] = cells.to_vec();
            span = Some(span.map_or((row, row), |(a, b)| (a.min(row), b.max(row))));
        }
        self.cursor = cursor;
        self.selection = selection;
        if core::mem::take(&mut self.full) {
            return Some((0, self.height));
        }
        let (a, b) = span?;
        Some((self.y0 + a * self.ch, (b - a + 1) * self.ch))
    }
}
