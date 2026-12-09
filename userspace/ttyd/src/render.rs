use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use term::vt::{self, Cell, Col};
use vise::Weight;
use vise::text;

use crate::console::Console;

const SIZE: u16 = 16;
const BG: u32 = 0x0c0e14;
const FG: u32 = 0xc8ccd4;
const ANSI: [u32; 16] = [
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

pub struct Renderer {
    width: usize,
    height: usize,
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
    mix(16) | mix(8) | mix(0)
}

fn dim(c: u32) -> u32 {
    blend(BG, c, 150)
}

impl Renderer {
    pub fn new(width: usize, height: usize) -> Self {
        let cw = text::measure("M", SIZE, Weight::Mono).max(6) as usize;
        let m = text::metrics(SIZE, Weight::Mono);
        let ch = (m.height + 2).max(8) as usize;
        let cols = (width / cw).max(1);
        let rows = (height / ch).max(1);
        Renderer {
            width,
            height,
            cw,
            ch,
            ascent: m.ascent + 1,
            cols,
            rows,
            x0: (width - cols * cw) / 2,
            y0: (height - rows * ch) / 2,
            glyphs: BTreeMap::new(),
            drawn: Vec::new(),
            cursor: None,
            full: true,
        }
    }

    pub fn grid(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    pub fn invalidate(&mut self) {
        self.full = true;
    }

    fn glyph(&mut self, c: char, bold: bool) -> &Glyph {
        self.glyphs.entry((c, bold)).or_insert_with(|| {
            let weight = if bold { Weight::MonoBold } else { Weight::Mono };
            let mut buf = [0u8; 4];
            let mut id = None;
            text::layout(c.encode_utf8(&mut buf), SIZE, weight, |g, _| id = Some(g));
            match id {
                Some(id) => text::with_glyph(weight, id, SIZE, |g| Glyph {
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

    fn draw_cell(&mut self, buf: &mut [u32], col: usize, row: usize, cell: Cell, cursor: bool) {
        let bold = cell.attr & vt::BOLD != 0;
        let mut fg = color(cell.fg, FG, bold);
        let mut bg = color(cell.bg, BG, false);
        if cell.attr & vt::REVERSE != 0 {
            core::mem::swap(&mut fg, &mut bg);
        }
        if cursor {
            core::mem::swap(&mut fg, &mut bg);
        }
        if cell.attr & vt::DIM != 0 {
            fg = dim(fg);
        }
        let (px, py) = (self.x0 + col * self.cw, self.y0 + row * self.ch);
        let (w, cw, ch) = (self.width, self.cw, self.ch);
        for y in py..py + ch {
            buf[y * w + px..y * w + px + cw].fill(bg);
        }
        if cell.attr & vt::UNDERLINE != 0 {
            let y = py + (self.ascent as usize + 2).min(ch - 1);
            buf[y * w + px..y * w + px + cw].fill(fg);
        }
        if cell.ch == ' ' || cell.ch == '\0' {
            return;
        }
        let base = py as i32 + self.ascent;
        let (height, limit_x) = (self.height as i32, (px + cw) as i32);
        let g = self.glyph(cell.ch, bold);
        for gy in 0..g.height {
            let y = base + g.top + gy;
            if y < py as i32 || y >= height || y >= (py + ch) as i32 {
                continue;
            }
            for gx in 0..g.width {
                let x = px as i32 + g.left + gx;
                if x < px as i32 || x >= limit_x {
                    continue;
                }
                let a = g.data[(gy * g.width + gx) as usize];
                if a > 0 {
                    let i = y as usize * w + x as usize;
                    buf[i] = blend(bg, fg, a);
                }
            }
        }
    }

    pub fn draw(&mut self, c: &mut Console, buf: &mut [u32]) -> Option<(usize, usize)> {
        let cursor = (c.scroll == 0 && c.screen.cursor_visible).then(|| (c.screen.x.min(self.cols - 1), c.screen.y));
        if !self.full && !c.dirty && cursor == self.cursor {
            return None;
        }
        if self.drawn.len() != self.rows {
            self.drawn = vec![Vec::new(); self.rows];
            self.full = true;
        }
        if self.full {
            buf[..self.width * self.height].fill(BG);
        }
        let sb = c.screen.scrollback.len();
        let offset = c.scroll.min(sb);
        let mut span: Option<(usize, usize)> = None;
        for row in 0..self.rows.min(c.screen.rows) {
            let cells: Vec<Cell> = if row < offset { c.screen.scrollback[sb - offset + row].clone() } else { c.screen.row(row - offset).to_vec() };
            let cursor_row = cursor.is_some_and(|p| p.1 == row) || self.cursor.is_some_and(|p| p.1 == row);
            if !self.full && !cursor_row && self.drawn[row] == cells {
                continue;
            }
            for col in 0..self.cols {
                let cell = cells.get(col).copied().unwrap_or_default();
                self.draw_cell(buf, col, row, cell, cursor == Some((col, row)));
            }
            self.drawn[row] = cells;
            span = Some(span.map_or((row, row), |(a, b)| (a.min(row), b.max(row))));
        }
        self.cursor = cursor;
        c.dirty = false;
        if core::mem::take(&mut self.full) {
            return Some((0, self.height));
        }
        let (a, b) = span?;
        Some((self.y0 + a * self.ch, (b - a + 1) * self.ch))
    }
}
