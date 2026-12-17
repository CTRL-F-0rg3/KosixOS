//! Elantech touchpads on PS/2, hardware version 4 (most Elan pads from
//! 2012 on): absolute multi-finger mode with status, head and motion
//! packets for up to five fingers, fed to the shared gesture engine.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use gesture::{Contact, Gestures};
use rt::dev::INPUT_BTN;
use rt::{hw, time};

use crate::i8042::{ACK, Controller, read_within};

const SET_SCALING_1_1: u8 = 0xE6;
const SET_RESOLUTION: u8 = 0xE8;
const STATUS_REQUEST: u8 = 0xE9;
const ENABLE: u8 = 0xF4;
const CUSTOM: u8 = 0xF8;
const REGISTER_READWRITE: u8 = 0x11;

const QUERY_FW_ID: u8 = 0x00;
const QUERY_FW_VERSION: u8 = 0x01;
const REG_MODE: u8 = 0x07;
const MODE_ABSOLUTE_V4: u8 = 0x01;

const SLOTS: usize = 5;
const MOTION_WEIGHT: i32 = 5;
const BTN_RIGHT: u16 = 1;

pub struct Elantech {
    pub summary: String,
    y_max: i32,
    packet: [u8; 6],
    len: usize,
    slots: [Option<(i32, i32)>; SLOTS],
    gestures: Gestures,
    right: bool,
}

fn send(ctl: &Controller, v: u8) -> bool {
    ctl.send(true, v) == Some(ACK)
}

fn info(ctl: &Controller) -> Option<[u8; 3]> {
    if !send(ctl, STATUS_REQUEST) {
        return None;
    }
    Some([read_within(50)?, read_within(50)?, read_within(50)?])
}

/// Synaptics-style query: the argument as four 2-bit resolution settings.
fn sliced_query(ctl: &Controller, arg: u8) -> Option<[u8; 3]> {
    if !send(ctl, SET_SCALING_1_1) {
        return None;
    }
    for i in 0..4 {
        if !send(ctl, SET_RESOLUTION) || !send(ctl, (arg >> (6 - 2 * i)) & 3) {
            return None;
        }
    }
    info(ctl)
}

fn custom_query(ctl: &Controller, arg: u8) -> Option<[u8; 3]> {
    if !send(ctl, CUSTOM) || !send(ctl, arg) {
        return None;
    }
    info(ctl)
}

fn write_reg(ctl: &Controller, reg: u8, value: u8) -> bool {
    [CUSTOM, REGISTER_READWRITE, CUSTOM, reg, CUSTOM, value, SET_SCALING_1_1].iter().all(|&b| send(ctl, b))
}

impl Elantech {
    /// After a reset: the Elantech magic, firmware version, absolute mode.
    pub fn init(ctl: &Controller) -> Option<Elantech> {
        if !(0..3).all(|_| send(ctl, SET_SCALING_1_1)) {
            return None;
        }
        let magic = info(ctl)?;
        if magic[0] != 0x3C || magic[1] != 0x03 || (magic[2] != 0xC8 && magic[2] != 0x00) {
            return None;
        }
        let v = sliced_query(ctl, QUERY_FW_VERSION)?;
        let fw = (v[0] as u32) << 16 | (v[1] as u32) << 8 | v[2] as u32;
        let hw_version = if fw < 0x020030 || fw == 0x020600 {
            1
        } else {
            match (fw >> 16) & 0x0F {
                2 | 4 => 2,
                5 => 3,
                _ => 4,
            }
        };
        if hw_version != 4 {
            rt::println!("[ps2d] Elantech fw {fw:06x}: wersja sprzętu {hw_version} nieobsługiwana, tryb myszy");
            return None;
        }
        if !write_reg(ctl, REG_MODE, MODE_ABSOLUTE_V4) {
            return None;
        }
        let range = custom_query(ctl, QUERY_FW_ID).unwrap_or([0x3B, 0xFF, 0xFF]);
        let x_max = ((range[0] as i32 & 0x0F) << 8 | range[1] as i32).max(100);
        let y_max = ((range[0] as i32 & 0xF0) << 4 | range[2] as i32).max(100);
        if !send(ctl, ENABLE) {
            return None;
        }
        Some(Elantech {
            summary: format!("Elantech v4, firmware {fw:06x}, {x_max}x{y_max}"),
            y_max,
            packet: [0; 6],
            len: 0,
            slots: [None; SLOTS],
            gestures: Gestures::new(x_max as i64, y_max as i64),
            right: false,
        })
    }

    pub fn feed(&mut self, byte: u8) {
        if self.len == 0 && byte & 0x0C != 0x04 {
            return;
        }
        if self.len == 3 && byte & 0x1C != 0x10 {
            self.len = 0;
            return;
        }
        self.packet[self.len] = byte;
        self.len += 1;
        if self.len == 6 {
            self.len = 0;
            self.packet_v4();
        }
    }

    fn packet_v4(&mut self) {
        let p = self.packet;
        match p[3] & 0x03 {
            0 => {
                // status: which slots hold a finger
                let mask = p[1] & 0x1F;
                for (i, s) in self.slots.iter_mut().enumerate() {
                    if mask & (1 << i) == 0 {
                        *s = None;
                    } else if s.is_none() {
                        *s = Some((-1, -1));
                    }
                }
            }
            1 => {
                let id = ((p[3] >> 5) as usize).wrapping_sub(1);
                let x = ((p[1] as i32 & 0x0F) << 8) | p[2] as i32;
                let y = self.y_max - (((p[4] as i32 & 0x0F) << 8) | p[5] as i32);
                if let Some(s) = self.slots.get_mut(id) {
                    *s = Some((x, y));
                }
            }
            2 => {
                let weight = if p[0] & 0x10 != 0 { MOTION_WEIGHT } else { 1 };
                let mut nudge = |id: usize, dx: u8, dy: u8| {
                    if let Some(Some((x, y))) = self.slots.get_mut(id) {
                        *x += dx as i8 as i32 * weight;
                        *y -= dy as i8 as i32 * weight;
                    }
                };
                nudge(((p[0] >> 5) as usize).wrapping_sub(1), p[1], p[2]);
                nudge(((p[3] >> 5) as usize).wrapping_sub(1), p[4], p[5]);
            }
            _ => return,
        }
        let contacts: Vec<Contact> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.filter(|&(x, _)| x >= 0).map(|(x, y)| Contact { id: i as i32, x, y }))
            .collect();
        let right = p[0] & 0x02 != 0;
        if right != self.right {
            hw::input_push(INPUT_BTN, BTN_RIGHT, right as i32);
            self.right = right;
        }
        self.gestures.frame(&contacts, p[0] & 0x01 != 0, time::now_ms(), &mut |kind, code, value| {
            hw::input_push(kind, code, value);
        });
    }
}
