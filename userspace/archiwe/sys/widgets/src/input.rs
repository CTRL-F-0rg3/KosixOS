use alloc::vec::Vec;

use wire::{Event, Key, Pointer};

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub x: i32,
    pub y: i32,
    pub inside: bool,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub double: bool,
    pub button: u8,
    pub scroll: i32,
    pub keys: Vec<Key>,
}

impl Input {
    pub fn pointer(&mut self, ev: Pointer) {
        match ev {
            Pointer::Move { x, y, held } => {
                (self.x, self.y, self.inside) = (x, y, true);
                self.down = held && self.down;
            }
            Pointer::Down { x, y, button, double } => {
                (self.x, self.y, self.inside) = (x, y, true);
                self.down = true;
                self.pressed = true;
                self.double = double;
                self.button = button;
            }
            Pointer::Up { x, y, .. } => {
                (self.x, self.y) = (x, y);
                self.down = false;
                self.released = true;
            }
            Pointer::Scroll { x, y, dy, .. } => {
                (self.x, self.y, self.inside) = (x, y, true);
                self.scroll += dy;
            }
            Pointer::Leave => {
                self.inside = false;
                if self.down {
                    self.down = false;
                    self.released = true;
                }
            }
            Pointer::Relative { .. } => {}
        }
    }

    pub fn key(&mut self, key: Key) {
        if key.pressed {
            self.keys.push(key);
        }
    }

    pub fn feed(&mut self, event: &Event) -> bool {
        match *event {
            Event::Pointer { ev, .. } => self.pointer(ev),
            Event::Key { key, .. } => self.key(key),
            _ => return false,
        }
        true
    }

    pub fn active(&self) -> bool {
        self.pressed || self.released || self.scroll != 0 || !self.keys.is_empty()
    }

    pub fn end_frame(&mut self) {
        self.pressed = false;
        self.released = false;
        self.double = false;
        self.scroll = 0;
        self.keys.clear();
    }
}
