use alloc::collections::VecDeque;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

const SCROLLBACK: usize = 2000;
const MAX_PARAMS: usize = 16;

pub const BOLD: u8 = 1;
pub const DIM: u8 = 2;
pub const UNDERLINE: u8 = 4;
pub const REVERSE: u8 = 8;
pub const ITALIC: u8 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Col {
    #[default]
    Default,
    Idx(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: Col,
    pub bg: Col,
    pub attr: u8,
}

impl Default for Cell {
    fn default() -> Self {
        Cell { ch: ' ', fg: Col::Default, bg: Col::Default, attr: 0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Pen {
    fg: Col,
    bg: Col,
    attr: u8,
}

impl Pen {
    fn blank(&self) -> Cell {
        Cell { ch: ' ', fg: Col::Default, bg: self.bg, attr: 0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Saved {
    x: usize,
    y: usize,
    pen: Pen,
    origin: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    Charset,
    Csi,
    Osc,
    OscEsc,
    Dcs,
    DcsEsc,
}

pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    grid: Vec<Vec<Cell>>,
    alt_grid: Option<Vec<Vec<Cell>>>,
    pub scrollback: VecDeque<Vec<Cell>>,
    pub x: usize,
    pub y: usize,
    wrap_next: bool,
    pen: Pen,
    top: usize,
    bottom: usize,
    saved: Saved,
    saved_main: Saved,
    pub cursor_visible: bool,
    pub app_cursor: bool,
    pub bracketed_paste: bool,
    autowrap: bool,
    insert: bool,
    origin: bool,
    tabs: Vec<bool>,
    state: State,
    params: Vec<u32>,
    private: u8,
    intermediate: u8,
    utf8: u32,
    utf8_left: u8,
    last: char,
    pub title: Option<alloc::string::String>,
    osc: Vec<u8>,
    pub replies: Vec<u8>,
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(2);
        Screen {
            cols,
            rows,
            grid: vec![vec![Cell::default(); cols]; rows],
            alt_grid: None,
            scrollback: VecDeque::new(),
            x: 0,
            y: 0,
            wrap_next: false,
            pen: Pen::default(),
            top: 0,
            bottom: rows - 1,
            saved: Saved::default(),
            saved_main: Saved::default(),
            cursor_visible: true,
            app_cursor: false,
            bracketed_paste: false,
            autowrap: true,
            insert: false,
            origin: false,
            tabs: (0..cols).map(|i| i % 8 == 0).collect(),
            state: State::Ground,
            params: Vec::new(),
            private: 0,
            intermediate: 0,
            utf8: 0,
            utf8_left: 0,
            last: ' ',
            title: None,
            osc: Vec::new(),
            replies: Vec::new(),
        }
    }

    pub fn alternate(&self) -> bool {
        self.alt_grid.is_some()
    }

    pub fn row(&self, y: usize) -> &[Cell] {
        &self.grid[y]
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(2);
        let rows = rows.max(2);
        if cols == self.cols && rows == self.rows {
            return;
        }
        let fit = |grid: &mut Vec<Vec<Cell>>, scrollback: Option<&mut VecDeque<Vec<Cell>>>, cursor: &mut usize| {
            for line in grid.iter_mut() {
                line.resize(cols, Cell::default());
            }
            if grid.len() > rows {
                let extra = grid.len() - rows;
                let used = grid.iter().rposition(|l| l.iter().any(|c| c.ch != ' ')).map_or(0, |i| i + 1);
                let drop_top = extra.min(used.saturating_sub(rows).max(cursor.saturating_sub(rows - 1)));
                let removed: Vec<Vec<Cell>> = grid.drain(..drop_top).collect();
                if let Some(sb) = scrollback {
                    sb.extend(removed);
                }
                *cursor = cursor.saturating_sub(drop_top);
                grid.truncate(rows);
            }
            while grid.len() < rows {
                grid.push(vec![Cell::default(); cols]);
            }
        };
        let mut y = self.y;
        fit(&mut self.grid, if self.alt_grid.is_none() { Some(&mut self.scrollback) } else { None }, &mut y);
        if let Some(main) = self.alt_grid.as_mut() {
            let mut my = self.saved_main.y;
            fit(main, Some(&mut self.scrollback), &mut my);
            self.saved_main.y = my.min(rows - 1);
        }
        while self.scrollback.len() > SCROLLBACK {
            self.scrollback.pop_front();
        }
        for line in self.scrollback.iter_mut() {
            line.resize(cols, Cell::default());
        }
        self.cols = cols;
        self.rows = rows;
        self.y = y.min(rows - 1);
        self.x = self.x.min(cols - 1);
        self.top = 0;
        self.bottom = rows - 1;
        self.tabs = (0..cols).map(|i| i % 8 == 0).collect();
        self.wrap_next = false;
    }

    pub fn feed(&mut self, data: &[u8]) {
        for &b in data {
            self.byte(b);
        }
    }

    fn byte(&mut self, b: u8) {
        match self.state {
            State::Ground => self.ground(b),
            State::Escape => self.escape(b),
            State::Charset => self.state = State::Ground,
            State::Csi => self.csi(b),
            State::Osc => match b {
                0x07 => self.osc_end(),
                0x1b => self.state = State::OscEsc,
                _ if self.osc.len() < 512 => self.osc.push(b),
                _ => {}
            },
            State::OscEsc => {
                if b == b'\\' {
                    self.osc_end();
                } else {
                    self.state = State::Ground;
                }
            }
            State::Dcs => {
                if b == 0x1b {
                    self.state = State::DcsEsc;
                } else if b == 0x07 {
                    self.state = State::Ground;
                }
            }
            State::DcsEsc => self.state = if b == b'\\' { State::Ground } else { State::Dcs },
        }
    }

    fn ground(&mut self, b: u8) {
        if self.utf8_left > 0 {
            if b & 0xc0 == 0x80 {
                self.utf8 = (self.utf8 << 6) | (b & 0x3f) as u32;
                self.utf8_left -= 1;
                if self.utf8_left == 0 {
                    let c = char::from_u32(self.utf8).unwrap_or('\u{fffd}');
                    self.print(c);
                }
                return;
            }
            self.utf8_left = 0;
            self.print('\u{fffd}');
        }
        match b {
            0x1b => {
                self.state = State::Escape;
                self.intermediate = 0;
            }
            0x07 | 0x00 | 0x0e | 0x0f | 0x7f => {}
            0x08 => {
                self.x = self.x.saturating_sub(1);
                self.wrap_next = false;
            }
            0x09 => self.tab(1),
            0x0a..=0x0c => self.linefeed(),
            0x0d => {
                self.x = 0;
                self.wrap_next = false;
            }
            0x01..=0x1f => {}
            0x20..=0x7e => self.print(b as char),
            0xc0..=0xdf => {
                self.utf8 = (b & 0x1f) as u32;
                self.utf8_left = 1;
            }
            0xe0..=0xef => {
                self.utf8 = (b & 0x0f) as u32;
                self.utf8_left = 2;
            }
            0xf0..=0xf7 => {
                self.utf8 = (b & 0x07) as u32;
                self.utf8_left = 3;
            }
            _ => self.print('\u{fffd}'),
        }
    }

    fn escape(&mut self, b: u8) {
        self.state = State::Ground;
        match b {
            b'[' => {
                self.state = State::Csi;
                self.params.clear();
                self.params.push(0);
                self.private = 0;
                self.intermediate = 0;
            }
            b']' => {
                self.state = State::Osc;
                self.osc.clear();
            }
            b'P' | b'X' | b'^' | b'_' => self.state = State::Dcs,
            b'(' | b')' | b'*' | b'+' | b'#' | b'%' => self.state = State::Charset,
            b'7' => self.save_cursor(),
            b'8' => self.restore_cursor(),
            b'D' => self.linefeed(),
            b'E' => {
                self.x = 0;
                self.linefeed();
            }
            b'H' => {
                if self.x < self.cols {
                    self.tabs[self.x] = true;
                }
            }
            b'M' => self.reverse_index(),
            b'c' => self.reset(),
            b'=' | b'>' => {}
            0x1b => self.state = State::Escape,
            _ => {}
        }
    }

    fn csi(&mut self, b: u8) {
        match b {
            b'0'..=b'9' => {
                if let Some(p) = self.params.last_mut() {
                    *p = p.saturating_mul(10).saturating_add((b - b'0') as u32).min(65535);
                }
            }
            b';' | b':' => {
                if self.params.len() < MAX_PARAMS {
                    self.params.push(0);
                }
            }
            b'?' | b'>' | b'<' | b'=' => self.private = b,
            0x20..=0x2f => self.intermediate = b,
            0x40..=0x7e => {
                self.state = State::Ground;
                self.dispatch(b);
            }
            0x1b => self.state = State::Escape,
            0x18 | 0x1a => self.state = State::Ground,
            _ => {}
        }
    }

    fn osc_end(&mut self) {
        self.state = State::Ground;
        let text = core::str::from_utf8(&self.osc).unwrap_or("");
        if let Some((kind, value)) = text.split_once(';')
            && matches!(kind, "0" | "2")
        {
            self.title = Some(value.into());
        }
    }

    fn param(&self, i: usize, default: u32) -> u32 {
        match self.params.get(i) {
            Some(&0) | None => default,
            Some(&v) => v,
        }
    }

    fn n(&self) -> usize {
        self.param(0, 1) as usize
    }

    fn dispatch(&mut self, b: u8) {
        if self.intermediate != 0 && b != b'q' && b != b'p' {
            return;
        }
        let n = self.n();
        match (self.private, b) {
            (0, b'@') => self.insert_chars(n),
            (0, b'A') => self.move_to(self.x, self.y.saturating_sub(n).max(if self.y >= self.top { self.top } else { 0 })),
            (0, b'B') | (0, b'e') => self.move_to(self.x, (self.y + n).min(if self.y <= self.bottom { self.bottom } else { self.rows - 1 })),
            (0, b'C') | (0, b'a') => self.move_to(self.x + n, self.y),
            (0, b'D') => self.move_to(self.x.saturating_sub(n), self.y),
            (0, b'E') => self.move_to(0, (self.y + n).min(self.bottom)),
            (0, b'F') => self.move_to(0, self.y.saturating_sub(n).max(self.top)),
            (0, b'G') | (0, b'`') => self.move_to(n - 1, self.y),
            (0, b'H') | (0, b'f') => {
                let base = if self.origin { self.top } else { 0 };
                let row = self.param(0, 1) as usize - 1 + base;
                let col = self.param(1, 1) as usize - 1;
                self.move_to(col, row);
            }
            (0, b'I') => self.tab(n),
            (0, b'Z') => {
                for _ in 0..n {
                    self.x = self.x.saturating_sub(1);
                    while self.x > 0 && !self.tabs[self.x] {
                        self.x -= 1;
                    }
                }
            }
            (0, b'J') | (b'?', b'J') => self.erase_display(self.param(0, 0)),
            (0, b'K') | (b'?', b'K') => self.erase_line(self.param(0, 0)),
            (0, b'L') => self.insert_lines(n),
            (0, b'M') => self.delete_lines(n),
            (0, b'P') => self.delete_chars(n),
            (0, b'S') => self.scroll_up(self.top, self.bottom, n),
            (0, b'T') => self.scroll_down(self.top, self.bottom, n),
            (0, b'X') => {
                let blank = self.pen.blank();
                let end = (self.x + n).min(self.cols);
                for c in &mut self.grid[self.y][self.x..end] {
                    *c = blank;
                }
            }
            (0, b'b') => {
                let c = self.last;
                for _ in 0..n.min(4096) {
                    self.print(c);
                }
            }
            (0, b'c') => self.replies.extend_from_slice(b"\x1b[?62;22c"),
            (b'>', b'c') => self.replies.extend_from_slice(b"\x1b[>1;10;0c"),
            (0, b'd') => {
                let base = if self.origin { self.top } else { 0 };
                self.move_to(self.x, n - 1 + base);
            }
            (0, b'g') => match self.param(0, 0) {
                0 if self.x < self.cols => self.tabs[self.x] = false,
                3 => self.tabs.iter_mut().for_each(|t| *t = false),
                _ => {}
            },
            (0, b'h') | (0, b'l') => {
                let on = b == b'h';
                for &p in &self.params {
                    if p == 4 {
                        self.insert = on;
                    }
                }
            }
            (b'?', b'h') | (b'?', b'l') => {
                let on = b == b'h';
                let params = self.params.clone();
                for p in params {
                    self.private_mode(p, on);
                }
            }
            (0, b'm') => self.sgr(),
            (0, b'n') => match self.param(0, 0) {
                5 => self.replies.extend_from_slice(b"\x1b[0n"),
                6 => {
                    let base = if self.origin { self.top } else { 0 };
                    let r = format!("\x1b[{};{}R", self.y - base + 1, self.x.min(self.cols - 1) + 1);
                    self.replies.extend_from_slice(r.as_bytes());
                }
                _ => {}
            },
            (0, b'r') => {
                let top = self.param(0, 1) as usize - 1;
                let bottom = (self.param(1, self.rows as u32) as usize).min(self.rows) - 1;
                if top < bottom {
                    self.top = top;
                    self.bottom = bottom;
                    let base = if self.origin { self.top } else { 0 };
                    self.move_to(0, base);
                }
            }
            (0, b's') => self.save_cursor(),
            (0, b'u') => self.restore_cursor(),
            (0, b't') => {
                if self.param(0, 0) == 18 {
                    let r = format!("\x1b[8;{};{}t", self.rows, self.cols);
                    self.replies.extend_from_slice(r.as_bytes());
                }
            }
            _ => {}
        }
    }

    fn private_mode(&mut self, p: u32, on: bool) {
        match p {
            1 => self.app_cursor = on,
            6 => {
                self.origin = on;
                self.move_to(0, if on { self.top } else { 0 });
            }
            7 => self.autowrap = on,
            25 => self.cursor_visible = on,
            47 | 1047 => self.set_alternate(on, false),
            1048 => {
                if on {
                    self.save_cursor()
                } else {
                    self.restore_cursor()
                }
            }
            1049 => self.set_alternate(on, true),
            2004 => self.bracketed_paste = on,
            _ => {}
        }
    }

    fn set_alternate(&mut self, on: bool, cursor: bool) {
        if on == self.alt_grid.is_some() {
            return;
        }
        if on {
            if cursor {
                self.saved_main = Saved { x: self.x, y: self.y, pen: self.pen, origin: self.origin };
            }
            let blank = vec![vec![Cell::default(); self.cols]; self.rows];
            self.alt_grid = Some(core::mem::replace(&mut self.grid, blank));
        } else if let Some(main) = self.alt_grid.take() {
            self.grid = main;
            if cursor {
                let s = self.saved_main;
                self.x = s.x.min(self.cols - 1);
                self.y = s.y.min(self.rows - 1);
                self.pen = s.pen;
                self.origin = s.origin;
            }
        }
        self.top = 0;
        self.bottom = self.rows - 1;
        self.wrap_next = false;
    }

    fn sgr(&mut self) {
        let params = self.params.clone();
        let mut i = 0;
        while i < params.len() {
            let p = params[i];
            match p {
                0 => self.pen = Pen::default(),
                1 => self.pen.attr |= BOLD,
                2 => self.pen.attr |= DIM,
                3 => self.pen.attr |= ITALIC,
                4 => self.pen.attr |= UNDERLINE,
                7 => self.pen.attr |= REVERSE,
                21 | 22 => self.pen.attr &= !(BOLD | DIM),
                23 => self.pen.attr &= !ITALIC,
                24 => self.pen.attr &= !UNDERLINE,
                27 => self.pen.attr &= !REVERSE,
                30..=37 => self.pen.fg = Col::Idx((p - 30) as u8),
                39 => self.pen.fg = Col::Default,
                40..=47 => self.pen.bg = Col::Idx((p - 40) as u8),
                49 => self.pen.bg = Col::Default,
                90..=97 => self.pen.fg = Col::Idx((p - 90 + 8) as u8),
                100..=107 => self.pen.bg = Col::Idx((p - 100 + 8) as u8),
                38 | 48 => {
                    let col = match params.get(i + 1) {
                        Some(5) => {
                            i += 2;
                            params.get(i).map(|&v| Col::Idx(v.min(255) as u8))
                        }
                        Some(2) => {
                            let get = |k: usize| params.get(k).copied().unwrap_or(0).min(255) as u8;
                            let c = Col::Rgb(get(i + 2), get(i + 3), get(i + 4));
                            i += 4;
                            Some(c)
                        }
                        _ => None,
                    };
                    if let Some(c) = col {
                        if p == 38 {
                            self.pen.fg = c;
                        } else {
                            self.pen.bg = c;
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn reset(&mut self) {
        let (cols, rows) = (self.cols, self.rows);
        let scrollback = core::mem::take(&mut self.scrollback);
        *self = Screen::new(cols, rows);
        self.scrollback = scrollback;
    }

    fn save_cursor(&mut self) {
        self.saved = Saved { x: self.x, y: self.y, pen: self.pen, origin: self.origin };
    }

    fn restore_cursor(&mut self) {
        let s = self.saved;
        self.x = s.x.min(self.cols - 1);
        self.y = s.y.min(self.rows - 1);
        self.pen = s.pen;
        self.origin = s.origin;
        self.wrap_next = false;
    }

    fn move_to(&mut self, x: usize, y: usize) {
        self.x = x.min(self.cols - 1);
        self.y = y.min(self.rows - 1);
        self.wrap_next = false;
    }

    fn tab(&mut self, n: usize) {
        for _ in 0..n {
            self.x = (self.x + 1).min(self.cols - 1);
            while self.x < self.cols - 1 && !self.tabs[self.x] {
                self.x += 1;
            }
        }
        self.wrap_next = false;
    }

    fn print(&mut self, c: char) {
        self.last = c;
        if self.wrap_next && self.autowrap {
            self.x = 0;
            self.linefeed();
        }
        self.wrap_next = false;
        if self.insert {
            self.insert_chars(1);
        }
        let pen = self.pen;
        self.grid[self.y][self.x] = Cell { ch: c, fg: pen.fg, bg: pen.bg, attr: pen.attr };
        if self.x + 1 < self.cols {
            self.x += 1;
        } else {
            self.wrap_next = true;
        }
    }

    fn linefeed(&mut self) {
        self.wrap_next = false;
        if self.y == self.bottom {
            self.scroll_up(self.top, self.bottom, 1);
        } else if self.y + 1 < self.rows {
            self.y += 1;
        }
    }

    fn reverse_index(&mut self) {
        if self.y == self.top {
            self.scroll_down(self.top, self.bottom, 1);
        } else {
            self.y = self.y.saturating_sub(1);
        }
    }

    fn blank_line(&self) -> Vec<Cell> {
        vec![self.pen.blank(); self.cols]
    }

    fn scroll_up(&mut self, top: usize, bottom: usize, n: usize) {
        let n = n.min(bottom + 1 - top);
        for _ in 0..n {
            let line = self.grid.remove(top);
            if top == 0 && self.alt_grid.is_none() {
                self.scrollback.push_back(line);
                if self.scrollback.len() > SCROLLBACK {
                    self.scrollback.pop_front();
                }
            }
            let blank = self.blank_line();
            self.grid.insert(bottom, blank);
        }
    }

    fn scroll_down(&mut self, top: usize, bottom: usize, n: usize) {
        let n = n.min(bottom + 1 - top);
        for _ in 0..n {
            self.grid.remove(bottom);
            let blank = self.blank_line();
            self.grid.insert(top, blank);
        }
    }

    fn insert_lines(&mut self, n: usize) {
        if self.y >= self.top && self.y <= self.bottom {
            self.scroll_down(self.y, self.bottom, n);
            self.x = 0;
        }
    }

    fn delete_lines(&mut self, n: usize) {
        if self.y >= self.top && self.y <= self.bottom {
            self.scroll_up_region(self.y, self.bottom, n);
            self.x = 0;
        }
    }

    fn scroll_up_region(&mut self, top: usize, bottom: usize, n: usize) {
        let n = n.min(bottom + 1 - top);
        for _ in 0..n {
            self.grid.remove(top);
            let blank = self.blank_line();
            self.grid.insert(bottom, blank);
        }
    }

    fn insert_chars(&mut self, n: usize) {
        let blank = self.pen.blank();
        let row = &mut self.grid[self.y];
        let n = n.min(self.cols - self.x);
        for _ in 0..n {
            row.pop();
            row.insert(self.x, blank);
        }
    }

    fn delete_chars(&mut self, n: usize) {
        let blank = self.pen.blank();
        let row = &mut self.grid[self.y];
        let n = n.min(self.cols - self.x);
        for _ in 0..n {
            row.remove(self.x);
            row.push(blank);
        }
        self.wrap_next = false;
    }

    fn erase_line(&mut self, mode: u32) {
        let blank = self.pen.blank();
        let cols = self.cols;
        let x = self.x.min(cols - 1);
        let row = &mut self.grid[self.y];
        let range = match mode {
            0 => x..cols,
            1 => 0..x + 1,
            _ => 0..cols,
        };
        for c in &mut row[range] {
            *c = blank;
        }
    }

    fn erase_display(&mut self, mode: u32) {
        let blank = self.pen.blank();
        match mode {
            0 => {
                self.erase_line(0);
                for row in &mut self.grid[self.y + 1..] {
                    row.fill(blank);
                }
            }
            1 => {
                self.erase_line(1);
                for row in &mut self.grid[..self.y] {
                    row.fill(blank);
                }
            }
            3 => self.scrollback.clear(),
            _ => {
                for row in &mut self.grid {
                    row.fill(blank);
                }
            }
        }
    }

    pub fn text_lines(&self) -> Vec<alloc::string::String> {
        let mut out: Vec<alloc::string::String> = self.grid.iter().map(|row| row.iter().map(|c| c.ch).collect::<alloc::string::String>().trim_end().into()).collect();
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        out
    }
}
