use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use sys_app::wire::{Key, MOD_CTRL};

use crate::syntax::Language;

const TAB: &str = "    ";
const KEY_ENTER: u16 = 0x28;
const KEY_BACKSPACE: u16 = 0x2A;
const KEY_TAB: u16 = 0x2B;
const KEY_HOME: u16 = 0x4A;
const KEY_PAGE_UP: u16 = 0x4B;
const KEY_DELETE: u16 = 0x4C;
const KEY_END: u16 = 0x4D;
const KEY_PAGE_DOWN: u16 = 0x4E;
const KEY_RIGHT: u16 = 0x4F;
const KEY_LEFT: u16 = 0x50;
const KEY_DOWN: u16 = 0x51;
const KEY_UP: u16 = 0x52;
const PAGE: usize = 20;

pub struct Buffer {
    pub path: String,
    pub lines: Vec<String>,
    pub line: usize,
    pub col: usize,
    pub scroll: i32,
    pub dirty: bool,
    pub language: Language,
}

fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(i, _)| i)
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

impl Buffer {
    pub fn load(path: &str) -> Result<Buffer, &'static str> {
        let bytes = rt::fs::read(path).map_err(|e| e.message())?;
        let text = String::from_utf8(bytes).map_err(|_| "plik nie jest tekstem UTF-8")?;
        let mut lines: Vec<String> = text.split('\n').map(|l| String::from(l.trim_end_matches('\r')).replace('\t', TAB)).collect();
        if lines.is_empty() {
            lines = vec![String::new()];
        }
        Ok(Buffer { path: path.into(), lines, line: 0, col: 0, scroll: 0, dirty: false, language: Language::of(path) })
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn save(&mut self) -> Result<(), &'static str> {
        let text = self.lines.join("\n");
        rt::fs::write(&self.path, text.as_bytes()).map_err(|e| e.message())?;
        self.dirty = false;
        Ok(())
    }

    pub fn place(&mut self, line: usize, col: usize) {
        self.line = line.min(self.lines.len() - 1);
        self.col = col.min(chars(&self.lines[self.line]));
    }

    pub fn follow(&mut self, rows: i32) {
        let line = self.line as i32;
        if line < self.scroll {
            self.scroll = line;
        } else if line >= self.scroll + rows {
            self.scroll = line - rows + 1;
        }
    }

    fn insert(&mut self, text: &str) {
        let at = byte_at(&self.lines[self.line], self.col);
        self.lines[self.line].insert_str(at, text);
        self.col += chars(text);
        self.dirty = true;
    }

    fn newline(&mut self) {
        let current = &self.lines[self.line];
        let at = byte_at(current, self.col);
        let indent: String = current.chars().take_while(|c| *c == ' ').collect();
        let rest = String::from(&current[at..]);
        self.lines[self.line].truncate(at);
        let extra = if self.lines[self.line].trim_end().ends_with(['{', '(', '[', ':']) { TAB } else { "" };
        self.line += 1;
        self.lines.insert(self.line, alloc::format!("{indent}{extra}{rest}"));
        self.col = chars(&indent) + chars(extra);
        self.dirty = true;
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            let line = &mut self.lines[self.line];
            let before = &line[..byte_at(line, self.col)];
            let count = if before.ends_with(TAB) && before.chars().all(|c| c == ' ') { TAB.len() } else { 1 };
            for _ in 0..count {
                let at = byte_at(line, self.col - 1);
                line.remove(at);
                self.col -= 1;
            }
        } else if self.line > 0 {
            let rest = self.lines.remove(self.line);
            self.line -= 1;
            self.col = chars(&self.lines[self.line]);
            self.lines[self.line].push_str(&rest);
        } else {
            return;
        }
        self.dirty = true;
    }

    fn delete(&mut self) {
        let len = chars(&self.lines[self.line]);
        if self.col < len {
            let line = &mut self.lines[self.line];
            let at = byte_at(line, self.col);
            line.remove(at);
        } else if self.line + 1 < self.lines.len() {
            let next = self.lines.remove(self.line + 1);
            self.lines[self.line].push_str(&next);
        } else {
            return;
        }
        self.dirty = true;
    }

    fn vertical(&mut self, line: usize) {
        self.line = line.min(self.lines.len() - 1);
        self.col = self.col.min(chars(&self.lines[self.line]));
    }

    pub fn key(&mut self, key: &Key, _shift: bool) {
        if !key.pressed {
            return;
        }
        let len = chars(&self.lines[self.line]);
        match key.usage {
            KEY_ENTER => self.newline(),
            KEY_BACKSPACE => self.backspace(),
            KEY_DELETE => self.delete(),
            KEY_TAB => self.insert(TAB),
            KEY_LEFT if self.col > 0 => self.col -= 1,
            KEY_LEFT if self.line > 0 => {
                self.line -= 1;
                self.col = chars(&self.lines[self.line]);
            }
            KEY_RIGHT if self.col < len => self.col += 1,
            KEY_RIGHT if self.line + 1 < self.lines.len() => {
                self.line += 1;
                self.col = 0;
            }
            KEY_UP => self.vertical(self.line.saturating_sub(1)),
            KEY_DOWN => self.vertical(self.line + 1),
            KEY_PAGE_UP => self.vertical(self.line.saturating_sub(PAGE)),
            KEY_PAGE_DOWN => self.vertical(self.line + PAGE),
            KEY_HOME => self.col = self.lines[self.line].chars().take_while(|c| *c == ' ').count().min(if self.col == 0 { usize::MAX } else { self.col - 1 }),
            KEY_END => self.col = len,
            _ => {
                if key.mods & MOD_CTRL != 0 {
                    return;
                }
                if let Some(c) = key.text.filter(|c| !c.is_control()) {
                    let mut tmp = [0u8; 4];
                    self.insert(c.encode_utf8(&mut tmp));
                }
            }
        }
    }
}
