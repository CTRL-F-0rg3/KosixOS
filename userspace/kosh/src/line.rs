use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::io::{self, STDIN, STDOUT, Termios};

pub enum Read {
    Line(String),
    Interrupt,
    Eof,
}

pub struct Editor {
    pub history: Vec<String>,
    pending: Vec<u8>,
}

fn common_prefix(items: &[String]) -> String {
    let Some(first) = items.first() else { return String::new() };
    let mut len = first.len();
    for s in &items[1..] {
        len = len.min(first.bytes().zip(s.bytes()).take_while(|(a, b)| a == b).count());
    }
    while !first.is_char_boundary(len) {
        len -= 1;
    }
    String::from(&first[..len])
}

struct State<'a> {
    prompt: &'a str,
    buf: Vec<char>,
    cursor: usize,
}

impl State<'_> {
    fn redraw(&self) {
        let text: String = self.buf.iter().collect();
        let back = self.buf.len() - self.cursor;
        let mut s = format!("\r{}{}\x1b[K", self.prompt, text);
        if back > 0 {
            s.push_str(&format!("\x1b[{back}D"));
        }
        io::write_all(STDOUT, s.as_bytes());
    }

    fn set(&mut self, s: &str) {
        self.buf = s.chars().collect();
        self.cursor = self.buf.len();
    }

    fn word_start(&self) -> usize {
        let mut i = self.cursor;
        while i > 0 && self.buf[i - 1] == ' ' {
            i -= 1;
        }
        while i > 0 && self.buf[i - 1] != ' ' {
            i -= 1;
        }
        i
    }
}

impl Editor {
    pub fn new() -> Self {
        Editor { history: Vec::new(), pending: Vec::new() }
    }

    fn byte(&mut self) -> Option<u8> {
        if !self.pending.is_empty() {
            return Some(self.pending.remove(0));
        }
        let mut b = [0u8; 64];
        let n = io::read(STDIN, &mut b);
        if n <= 0 {
            return None;
        }
        self.pending.extend_from_slice(&b[1..n as usize]);
        Some(b[0])
    }

    fn utf8(&mut self, first: u8) -> Option<char> {
        let extra = match first {
            0xc0..=0xdf => 1,
            0xe0..=0xef => 2,
            0xf0..=0xf7 => 3,
            _ => return None,
        };
        let mut bytes = alloc::vec![first];
        for _ in 0..extra {
            bytes.push(self.byte()?);
        }
        core::str::from_utf8(&bytes).ok()?.chars().next()
    }

    fn escape(&mut self) -> Option<String> {
        let b = self.byte()?;
        let mut seq = String::new();
        seq.push(b as char);
        if b == b'[' || b == b'O' {
            loop {
                let c = self.byte()?;
                seq.push(c as char);
                if (0x40..=0x7e).contains(&c) {
                    break;
                }
            }
        }
        Some(seq)
    }

    pub fn read(&mut self, prompt: &str, complete: &dyn Fn(&str, bool) -> Vec<String>) -> Read {
        let saved = Termios::get(STDIN);
        if let Some(t) = saved {
            t.raw().set(STDIN);
        }
        let r = self.edit(prompt, complete, saved.is_some());
        if let Some(t) = saved {
            t.set(STDIN);
        }
        r
    }

    fn edit(&mut self, prompt: &str, complete: &dyn Fn(&str, bool) -> Vec<String>, tty: bool) -> Read {
        let mut st = State { prompt, buf: Vec::new(), cursor: 0 };
        if !tty {
            let mut line = Vec::new();
            loop {
                match self.byte() {
                    None if line.is_empty() => return Read::Eof,
                    None | Some(b'\n') => return Read::Line(String::from_utf8_lossy(&line).into_owned()),
                    Some(b) => line.push(b),
                }
            }
        }
        io::write_all(STDOUT, prompt.as_bytes());
        let mut hist = self.history.len();
        let mut draft = String::new();
        let mut tabbed = false;
        loop {
            let Some(b) = self.byte() else { return Read::Eof };
            let was_tab = tabbed;
            tabbed = false;
            match b {
                b'\r' | b'\n' => {
                    io::write_all(STDOUT, b"\r\n");
                    let line: String = st.buf.iter().collect();
                    if !line.trim().is_empty() && self.history.last() != Some(&line) {
                        self.history.push(line.clone());
                    }
                    return Read::Line(line);
                }
                3 => {
                    io::write_all(STDOUT, b"^C\r\n");
                    return Read::Interrupt;
                }
                4 if st.buf.is_empty() => {
                    io::write_all(STDOUT, b"\r\n");
                    return Read::Eof;
                }
                4 => {
                    if st.cursor < st.buf.len() {
                        st.buf.remove(st.cursor);
                    }
                }
                1 => st.cursor = 0,
                5 => st.cursor = st.buf.len(),
                2 => st.cursor = st.cursor.saturating_sub(1),
                6 => st.cursor = (st.cursor + 1).min(st.buf.len()),
                11 => st.buf.truncate(st.cursor),
                12 => {
                    io::write_all(STDOUT, b"\x1b[H\x1b[2J");
                }
                21 => {
                    st.buf.drain(..st.cursor);
                    st.cursor = 0;
                }
                23 => {
                    let start = st.word_start();
                    st.buf.drain(start..st.cursor);
                    st.cursor = start;
                }
                8 | 0x7f => {
                    if st.cursor > 0 {
                        st.cursor -= 1;
                        st.buf.remove(st.cursor);
                    }
                }
                b'\t' => {
                    let before: String = st.buf[..st.cursor].iter().collect();
                    let first = !before.trim_start().contains(' ');
                    let start = st.word_start();
                    let word: String = st.buf[start..st.cursor].iter().collect();
                    let mut items = complete(&word, first);
                    items.sort();
                    items.dedup();
                    let prefix = common_prefix(&items);
                    if items.len() == 1 {
                        let mut s = items[0].clone();
                        if !s.ends_with('/') {
                            s.push(' ');
                        }
                        let tail: Vec<char> = s.chars().collect();
                        st.buf.splice(start..st.cursor, tail.iter().copied());
                        st.cursor = start + tail.len();
                    } else if prefix.chars().count() > word.chars().count() {
                        let tail: Vec<char> = prefix.chars().collect();
                        st.buf.splice(start..st.cursor, tail.iter().copied());
                        st.cursor = start + tail.len();
                    } else if items.len() > 1 {
                        if was_tab {
                            let names: Vec<&str> = items.iter().map(|s| s.rsplit('/').find(|p| !p.is_empty()).unwrap_or(s)).collect();
                            let list = names.join("  ");
                            io::write_all(STDOUT, format!("\r\n{list}\r\n").as_bytes());
                        } else {
                            tabbed = true;
                        }
                    }
                }
                0x1b => {
                    let Some(seq) = self.escape() else { continue };
                    match seq.as_str() {
                        "[A" | "OA" => {
                            if hist > 0 {
                                if hist == self.history.len() {
                                    draft = st.buf.iter().collect();
                                }
                                hist -= 1;
                                let h = self.history[hist].clone();
                                st.set(&h);
                            }
                        }
                        "[B" | "OB" => {
                            if hist < self.history.len() {
                                hist += 1;
                                let h = if hist == self.history.len() { draft.clone() } else { self.history[hist].clone() };
                                st.set(&h);
                            }
                        }
                        "[C" | "OC" => st.cursor = (st.cursor + 1).min(st.buf.len()),
                        "[D" | "OD" => st.cursor = st.cursor.saturating_sub(1),
                        "[H" | "OH" | "[1~" | "[7~" => st.cursor = 0,
                        "[F" | "OF" | "[4~" | "[8~" => st.cursor = st.buf.len(),
                        "[3~" => {
                            if st.cursor < st.buf.len() {
                                st.buf.remove(st.cursor);
                            }
                        }
                        "[1;5C" | "f" => {
                            while st.cursor < st.buf.len() && st.buf[st.cursor] == ' ' {
                                st.cursor += 1;
                            }
                            while st.cursor < st.buf.len() && st.buf[st.cursor] != ' ' {
                                st.cursor += 1;
                            }
                        }
                        "[1;5D" | "b" => st.cursor = st.word_start(),
                        _ => {}
                    }
                }
                0x20..=0x7e => {
                    st.buf.insert(st.cursor, b as char);
                    st.cursor += 1;
                }
                0xc0..=0xf7 => {
                    if let Some(c) = self.utf8(b) {
                        st.buf.insert(st.cursor, c);
                        st.cursor += 1;
                    }
                }
                _ => {}
            }
            st.redraw();
        }
    }
}
