use alloc::vec::Vec;

use rt::dev::{INPUT_ABS, INPUT_BTN, INPUT_KEY, INPUT_REL, InputEvent};

pub use term::keys::{Key, KeyEvent, Keyboard};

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
    pub kb: Keyboard,
    width: i32,
    height: i32,
    events: Vec<Event>,
    abs_x: Option<i32>,
    speed: i32,
    natural: bool,
    carry: (i32, i32),
}

impl Input {
    pub fn new(width: i32, height: i32) -> Self {
        Input {
            x: width / 2,
            y: height / 2,
            buttons: 0,
            kb: Keyboard::new(),
            width,
            height,
            events: Vec::new(),
            abs_x: None,
            speed: 100,
            natural: false,
            carry: (0, 0),
        }
    }

    pub fn configure(&mut self, polish: bool, delay: u64, rate: u64) {
        self.kb.configure(polish, delay, rate);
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

    pub fn feed(&mut self, ev: &InputEvent, now: u64) {
        match ev.kind {
            INPUT_KEY => {
                let ev = self.kb.press(ev.code, ev.value != 0, now);
                self.events.push(Event::Key(ev));
            }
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
        if let Some(ev) = self.kb.tick(now) {
            self.events.push(Event::Key(ev));
        }
    }

    pub fn reset_keys(&mut self) {
        self.kb.reset();
        self.buttons = 0;
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.kb.next_deadline()
    }

    pub fn drain(&mut self) -> Vec<Event> {
        core::mem::take(&mut self.events)
    }
}
