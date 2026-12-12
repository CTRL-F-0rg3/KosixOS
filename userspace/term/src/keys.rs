use alloc::format;
use alloc::vec::Vec;

pub const MOD_SHIFT: u8 = 1;
pub const MOD_CTRL: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_LOGO: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Enter,
    Escape,
    Backspace,
    Tab,
    Space,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    Shift,
    Ctrl,
    Alt,
    AltGr,
    Logo,
    CapsLock,
    Unknown(u16),
}

impl Key {
    pub fn from_usage(u: u16) -> Key {
        const DIGITS: &[u8; 10] = b"1234567890";
        const PUNCT: &[(u16, char)] = &[
            (45, '-'),
            (46, '='),
            (47, '['),
            (48, ']'),
            (49, '\\'),
            (51, ';'),
            (52, '\''),
            (53, '`'),
            (54, ','),
            (55, '.'),
            (56, '/'),
        ];
        match u {
            4..=29 => Key::Char((b'a' + (u - 4) as u8) as char),
            30..=39 => Key::Char(DIGITS[(u - 30) as usize] as char),
            40 => Key::Enter,
            41 => Key::Escape,
            42 => Key::Backspace,
            43 => Key::Tab,
            44 => Key::Space,
            57 => Key::CapsLock,
            58..=69 => Key::F((u - 57) as u8),
            74 => Key::Home,
            75 => Key::PageUp,
            76 => Key::Delete,
            77 => Key::End,
            78 => Key::PageDown,
            79 => Key::Right,
            80 => Key::Left,
            81 => Key::Down,
            82 => Key::Up,
            0xE0 | 0xE4 => Key::Ctrl,
            0xE1 | 0xE5 => Key::Shift,
            0xE2 => Key::Alt,
            0xE6 => Key::AltGr,
            0xE3 | 0xE7 => Key::Logo,
            _ => PUNCT.iter().find(|p| p.0 == u).map(|p| Key::Char(p.1)).unwrap_or(Key::Unknown(u)),
        }
    }

    pub fn is_modifier(&self) -> bool {
        matches!(self, Key::Shift | Key::Ctrl | Key::Alt | Key::AltGr | Key::Logo | Key::CapsLock)
    }

    pub fn name(&self) -> alloc::string::String {
        use alloc::string::ToString;
        match self {
            Key::Char(c) => c.to_string(),
            Key::Enter => "return".into(),
            Key::Escape => "escape".into(),
            Key::Backspace => "backspace".into(),
            Key::Tab => "tab".into(),
            Key::Space => "space".into(),
            Key::Delete => "delete".into(),
            Key::Left => "left".into(),
            Key::Right => "right".into(),
            Key::Up => "up".into(),
            Key::Down => "down".into(),
            Key::Home => "home".into(),
            Key::End => "end".into(),
            Key::PageUp => "pageup".into(),
            Key::PageDown => "pagedown".into(),
            Key::F(n) => alloc::format!("f{n}"),
            _ => "".into(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub altgr: bool,
    pub logo: bool,
    pub caps: bool,
}

impl Mods {
    pub fn bits(&self) -> u8 {
        (if self.shift { MOD_SHIFT } else { 0 })
            | (if self.ctrl { MOD_CTRL } else { 0 })
            | (if self.alt { MOD_ALT } else { 0 })
            | (if self.logo { MOD_LOGO } else { 0 })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    pub key: Key,
    pub usage: u16,
    pub pressed: bool,
    pub repeat: bool,
    pub text: Option<char>,
    pub mods: Mods,
}

fn shifted(c: char) -> char {
    match c {
        'a'..='z' => c.to_ascii_uppercase(),
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        '`' => '~',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        other => other,
    }
}

fn polish(c: char, upper: bool) -> Option<char> {
    let (lo, hi) = match c {
        'a' => ('ą', 'Ą'),
        'c' => ('ć', 'Ć'),
        'e' => ('ę', 'Ę'),
        'l' => ('ł', 'Ł'),
        'n' => ('ń', 'Ń'),
        'o' => ('ó', 'Ó'),
        's' => ('ś', 'Ś'),
        'x' => ('ź', 'Ź'),
        'z' => ('ż', 'Ż'),
        _ => return None,
    };
    Some(if upper { hi } else { lo })
}

pub struct Keyboard {
    pub mods: Mods,
    polish: bool,
    repeat_delay: u64,
    repeat_interval: u64,
    held: Option<(u16, u64)>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Keyboard {
    pub fn new() -> Self {
        Keyboard { mods: Mods::default(), polish: true, repeat_delay: 380, repeat_interval: 33, held: None }
    }

    pub fn configure(&mut self, polish: bool, delay: u64, rate: u64) {
        self.polish = polish;
        self.repeat_delay = delay;
        self.repeat_interval = (1000 / rate.max(1)).max(10);
    }

    pub fn reset(&mut self) {
        let caps = self.mods.caps;
        self.mods = Mods { caps, ..Mods::default() };
        self.held = None;
    }

    fn text_for(&self, key: Key) -> Option<char> {
        if self.mods.ctrl || self.mods.logo || (self.mods.alt && !self.mods.altgr) {
            return None;
        }
        match key {
            Key::Space => Some(' '),
            Key::Char(c) => {
                let letter = c.is_ascii_alphabetic();
                let upper = self.mods.shift ^ (letter && self.mods.caps);
                if self.mods.altgr && self.polish {
                    return polish(c, upper);
                }
                Some(if letter { if upper { c.to_ascii_uppercase() } else { c } } else if self.mods.shift { shifted(c) } else { c })
            }
            _ => None,
        }
    }

    pub fn press(&mut self, usage: u16, pressed: bool, now: u64) -> KeyEvent {
        let key = Key::from_usage(usage);
        match key {
            Key::Shift => self.mods.shift = pressed,
            Key::Ctrl => self.mods.ctrl = pressed,
            Key::Alt => self.mods.alt = pressed,
            Key::AltGr => self.mods.altgr = pressed,
            Key::Logo => self.mods.logo = pressed,
            Key::CapsLock if pressed => self.mods.caps = !self.mods.caps,
            _ => {}
        }
        if pressed && !key.is_modifier() {
            self.held = Some((usage, now + self.repeat_delay));
        } else if !pressed && self.held.is_some_and(|h| h.0 == usage) {
            self.held = None;
        }
        let text = if pressed { self.text_for(key) } else { None };
        KeyEvent { key, usage, pressed, repeat: false, text, mods: self.mods }
    }

    pub fn tick(&mut self, now: u64) -> Option<KeyEvent> {
        let (usage, at) = self.held?;
        if now < at {
            return None;
        }
        self.held = Some((usage, now + self.repeat_interval));
        let key = Key::from_usage(usage);
        Some(KeyEvent { key, usage, pressed: true, repeat: true, text: self.text_for(key), mods: self.mods })
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.held.map(|h| h.1)
    }
}

pub fn encode(ev: &KeyEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let m = ev.mods;
    let modifier = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let arrow = |c: char| -> Vec<u8> {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{c}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> { if modifier > 1 { format!("\x1b[{n};{modifier}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() } };
    let bytes = match ev.key {
        Key::Enter => b"\r".to_vec(),
        Key::Backspace if m.ctrl => b"\x17".to_vec(),
        Key::Backspace => b"\x7f".to_vec(),
        Key::Tab if m.shift => b"\x1b[Z".to_vec(),
        Key::Tab => b"\t".to_vec(),
        Key::Escape => b"\x1b".to_vec(),
        Key::Up => arrow('A'),
        Key::Down => arrow('B'),
        Key::Right => arrow('C'),
        Key::Left => arrow('D'),
        Key::Home => arrow('H'),
        Key::End => arrow('F'),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F(n @ 1..=4) => {
            let c = (b'P' + n - 1) as char;
            if modifier > 1 { format!("\x1b[1;{modifier}{c}").into_bytes() } else { format!("\x1bO{c}").into_bytes() }
        }
        Key::F(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][(n - 5) as usize]),
        Key::Space if m.ctrl => alloc::vec![0],
        Key::Char(c) if m.ctrl => {
            let b = match c.to_ascii_lowercase() {
                c @ 'a'..='z' => c as u8 - b'a' + 1,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '6' => 0x1e,
                '/' | '-' | '7' => 0x1f,
                '2' | '@' => 0,
                _ => return None,
            };
            if m.alt { alloc::vec![0x1b, b] } else { alloc::vec![b] }
        }
        _ => {
            let c = ev.text.or(if ev.key == Key::Space { Some(' ') } else { None })?;
            let mut buf = [0u8; 4];
            let s = c.encode_utf8(&mut buf);
            let mut v = Vec::new();
            if m.alt && !m.altgr {
                v.push(0x1b);
            }
            v.extend_from_slice(s.as_bytes());
            v
        }
    };
    Some(bytes)
}
