use alloc::vec::Vec;

use rt::dev::{INPUT_ABS, INPUT_BTN, INPUT_KEY, INPUT_REL, InputEvent};

use crate::config::{MOD_ALT, MOD_CTRL, MOD_LOGO, MOD_SHIFT};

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
    pub pressed: bool,
    pub repeat: bool,
    pub text: Option<char>,
    pub mods: Mods,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Motion { x: i32, y: i32 },
    Button { button: u8, pressed: bool },
    Scroll { dy: i32 },
    Key(KeyEvent),
}

pub struct Input {
    pub x: i32,
    pub y: i32,
    pub buttons: u8,
    pub mods: Mods,
    width: i32,
    height: i32,
    polish: bool,
    repeat_delay: u64,
    repeat_interval: u64,
    held: Option<(u16, u64)>,
    events: Vec<Event>,
    abs_x: Option<i32>,
    speed: i32,
    natural: bool,
    carry: (i32, i32),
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

impl Input {
    pub fn new(width: i32, height: i32) -> Self {
        Input {
            x: width / 2,
            y: height / 2,
            buttons: 0,
            mods: Mods::default(),
            width,
            height,
            polish: true,
            repeat_delay: 380,
            repeat_interval: 33,
            held: None,
            events: Vec::new(),
            abs_x: None,
            speed: 100,
            natural: false,
            carry: (0, 0),
        }
    }

    pub fn configure(&mut self, polish: bool, delay: u64, rate: u64) {
        self.polish = polish;
        self.repeat_delay = delay;
        self.repeat_interval = (1000 / rate.max(1)).max(10);
    }

    pub fn configure_pointer(&mut self, speed: i32, natural: bool) {
        self.speed = speed.clamp(25, 300);
        self.natural = natural;
    }

    fn scaled(&mut self, value: i32, vertical: bool) -> i32 {
        let carry = if vertical { &mut self.carry.1 } else { &mut self.carry.0 };
        let total = value * self.speed + *carry;
        *carry = total % 100;
        total / 100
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

    fn key(&mut self, usage: u16, pressed: bool, now: u64) {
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
        self.events.push(Event::Key(KeyEvent { key, pressed, repeat: false, text, mods: self.mods }));
    }

    pub fn feed(&mut self, ev: &InputEvent, now: u64) {
        match ev.kind {
            INPUT_KEY => self.key(ev.code, ev.value != 0, now),
            INPUT_REL => match ev.code {
                0 => {
                    let dx = self.scaled(ev.value, false);
                    self.motion(self.x + dx, self.y)
                }
                1 => {
                    let dy = self.scaled(ev.value, true);
                    self.motion(self.x, self.y + dy)
                }
                _ => self.events.push(Event::Scroll { dy: if self.natural { ev.value } else { -ev.value } }),
            },
            INPUT_ABS => match ev.code {
                0 => self.abs_x = Some(ev.value * (self.width - 1) / 32767),
                _ => {
                    let x = self.abs_x.take().unwrap_or(self.x);
                    self.motion(x, ev.value * (self.height - 1) / 32767);
                }
            },
            INPUT_BTN => {
                if let Some(x) = self.abs_x.take() {
                    self.motion(x, self.y);
                }
                let bit = 1u8 << ev.code.min(7);
                if ev.value != 0 {
                    self.buttons |= bit;
                } else {
                    self.buttons &= !bit;
                }
                self.events.push(Event::Button { button: ev.code as u8, pressed: ev.value != 0 });
            }
            _ => {}
        }
    }

    fn motion(&mut self, x: i32, y: i32) {
        let (x, y) = (x.clamp(0, self.width - 1), y.clamp(0, self.height - 1));
        if (x, y) != (self.x, self.y) {
            self.x = x;
            self.y = y;
            self.events.push(Event::Motion { x, y });
        }
    }

    pub fn flush_pending(&mut self) {
        if let Some(x) = self.abs_x.take() {
            self.motion(x, self.y);
        }
    }

    pub fn tick(&mut self, now: u64) {
        if let Some((usage, at)) = self.held
            && now >= at {
                let key = Key::from_usage(usage);
                let text = self.text_for(key);
                self.events.push(Event::Key(KeyEvent { key, pressed: true, repeat: true, text, mods: self.mods }));
                self.held = Some((usage, now + self.repeat_interval));
            }
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.held.map(|h| h.1)
    }

    pub fn drain(&mut self) -> Vec<Event> {
        core::mem::take(&mut self.events)
    }
}
