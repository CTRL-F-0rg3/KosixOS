use alloc::format;
use alloc::string::String;

use rt::dev::{INPUT_BTN, INPUT_REL};
use rt::hw;

use crate::i8042::{ACK, Controller, read, read_within};

const AXIS_X: u16 = 0;
const AXIS_Y: u16 = 1;
const AXIS_WHEEL: u16 = 2;

const RESET: u8 = 0xFF;
const RESET_OK: u8 = 0xAA;
const RESET_TIMEOUT_MS: u64 = 1500;
const SET_DEFAULTS: u8 = 0xF6;
const SET_RATE: u8 = 0xF3;
const GET_ID: u8 = 0xF2;
const ENABLE: u8 = 0xF4;

fn byte(b: Option<u8>) -> String {
    b.map_or(String::from("nic"), |v| format!("{v:02x}"))
}

pub struct Mouse {
    pub wheel: bool,
    packet: [u8; 4],
    len: usize,
    buttons: u8,
}

fn set_rate(ctl: &Controller, rate: u8) -> bool {
    ctl.send(true, SET_RATE) == Some(ACK) && ctl.send(true, rate) == Some(ACK)
}

impl Mouse {
    pub fn reset(ctl: &Controller) -> Result<(), String> {
        match ctl.send(true, RESET) {
            Some(ACK) => {}
            other => return Err(format!("reset: brak ACK ({})", byte(other))),
        }
        let result = read_within(RESET_TIMEOUT_MS);
        let _device_id = read_within(50);
        match result {
            Some(RESET_OK) => Ok(()),
            other => Err(format!("reset: zamiast AA przyszło {}", byte(other))),
        }
    }

    pub fn init(ctl: &Controller) -> Result<Mouse, String> {
        Self::reset(ctl)?;
        match ctl.send(true, SET_DEFAULTS) {
            Some(ACK) => {}
            other => return Err(format!("set defaults: {}", byte(other))),
        }
        let knock = [200, 100, 80].iter().all(|&r| set_rate(ctl, r));
        let wheel = knock && ctl.send(true, GET_ID) == Some(ACK) && read() == Some(3);
        set_rate(ctl, 100);
        match ctl.send(true, ENABLE) {
            Some(ACK) => Ok(Mouse { wheel, packet: [0; 4], len: 0, buttons: 0 }),
            other => Err(format!("enable: {}", byte(other))),
        }
    }

    pub fn feed(&mut self, byte: u8) {
        if self.len == 0 && byte & 0x08 == 0 {
            return;
        }
        self.packet[self.len] = byte;
        self.len += 1;
        if self.len == if self.wheel { 4 } else { 3 } {
            self.len = 0;
            self.emit();
        }
    }

    fn emit(&mut self) {
        let [head, x, y, z] = self.packet;
        if head & 0xC0 == 0 {
            let dx = x as i32 - if head & 0x10 != 0 { 256 } else { 0 };
            let dy = y as i32 - if head & 0x20 != 0 { 256 } else { 0 };
            if dx != 0 {
                hw::input_push(INPUT_REL, AXIS_X, dx);
            }
            if dy != 0 {
                hw::input_push(INPUT_REL, AXIS_Y, -dy);
            }
        }
        if self.wheel {
            let dz = ((z << 4) as i8 >> 4) as i32;
            if dz != 0 {
                hw::input_push(INPUT_REL, AXIS_WHEEL, -dz);
            }
        }
        let buttons = head & 0x07;
        let changed = buttons ^ self.buttons;
        for i in 0..3 {
            if changed & (1 << i) != 0 {
                hw::input_push(INPUT_BTN, i, ((buttons >> i) & 1) as i32);
            }
        }
        self.buttons = buttons;
    }
}
