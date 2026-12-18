//! Elantech touchpads on PS/2, hardware versions 2, 3 and 4 (Elan pads
//! from about 2008 on) in absolute mode, fed to the shared gesture engine:
//! v2 reports up to two finger positions in one packet, v3 two in a
//! head/tail packet pair, v4 up to five with status, head and motion
//! packets. Version 1 stays a plain mouse.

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
const REGISTER_WRITE: u8 = 0x11;
const REGISTER_READWRITE: u8 = 0x00;

const QUERY_FW_ID: u8 = 0x00;
const QUERY_FW_VERSION: u8 = 0x01;
const QUERY_CAPABILITIES: u8 = 0x02;

const FW_CRC: u32 = 0x4000;
const SLOTS: usize = 5;
const MOTION_WEIGHT: i32 = 5;
const BTN_RIGHT: u16 = 1;
const V3_DEBOUNCE: [u8; 6] = [0xC4, 0xFF, 0xFF, 0x02, 0xFF, 0xFF];

#[derive(Clone, Copy)]
enum Hw {
    /// Newer v2 firmware reports pressure and has one packet signature.
    V2 { pressure: bool },
    V3,
    V4,
}

pub struct Elantech {
    pub summary: String,
    hw: Hw,
    crc: bool,
    y_max: i32,
    packet: [u8; 6],
    len: usize,
    slots: [Option<(i32, i32)>; SLOTS],
    /// v3: the first finger of a two-finger head/tail pair.
    head: Option<(i32, i32)>,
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

fn write_reg(ctl: &Controller, hw: Hw, reg: u8, value: u8) -> bool {
    let v2 = [CUSTOM, REGISTER_WRITE, CUSTOM, reg, CUSTOM, value, SET_SCALING_1_1];
    let v3 = [CUSTOM, REGISTER_READWRITE, CUSTOM, reg, CUSTOM, value, SET_SCALING_1_1];
    let v4 = [CUSTOM, REGISTER_READWRITE, CUSTOM, reg, CUSTOM, REGISTER_READWRITE, CUSTOM, value, SET_SCALING_1_1];
    let seq: &[u8] = match hw {
        Hw::V2 { .. } => &v2,
        Hw::V3 => &v3,
        Hw::V4 => &v4,
    };
    seq.iter().all(|&b| send(ctl, b))
}

fn hardware(fw: u32) -> Option<Hw> {
    if fw < 0x020030 || fw == 0x020600 {
        return None;
    }
    match (fw >> 16) & 0x0F {
        2 | 4 => Some(Hw::V2 { pressure: fw >= 0x020800 }),
        5 => Some(Hw::V3),
        6.. => Some(Hw::V4),
        _ => None,
    }
}

fn set_absolute(ctl: &Controller, hw: Hw) -> bool {
    match hw {
        Hw::V2 { .. } => [(0x10, 0x54), (0x11, 0x88), (0x21, 0x60)].iter().all(|&(r, v)| write_reg(ctl, hw, r, v)),
        Hw::V3 => write_reg(ctl, hw, 0x10, 0x0B),
        Hw::V4 => write_reg(ctl, hw, 0x07, 0x01),
    }
}

fn range(ctl: &Controller, hw: Hw, fw: u32) -> (i32, i32) {
    if let Hw::V2 { .. } = hw {
        return match fw {
            0x020800 | 0x020B00 | 0x020030 => (1152, 768),
            0x040216 => (819, 405),
            0x040215 | 0x040219 => (900, 500),
            _ => {
                let i = if fw > 0x020800 && fw < 0x020900 { 1 } else { 2 };
                let caps = sliced_query(ctl, QUERY_CAPABILITIES).unwrap_or([0, 20, 14]);
                (((caps[1] as i32 - i) * 64).max(100), ((caps[2] as i32 - i) * 64).max(100))
            }
        };
    }
    let r = custom_query(ctl, QUERY_FW_ID).unwrap_or([0x3B, 0xFF, 0xFF]);
    let x_max = (r[0] as i32 & 0x0F) << 8 | r[1] as i32;
    let y_max = (r[0] as i32 & 0xF0) << 4 | r[2] as i32;
    (x_max.max(100), y_max.max(100))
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
        let Some(hw) = hardware(fw) else {
            rt::println!("[ps2d] Elantech fw {fw:06x}: wersja sprzętu 1 nieobsługiwana, tryb myszy");
            return None;
        };
        if !set_absolute(ctl, hw) {
            rt::println!("[ps2d] Elantech fw {fw:06x}: nie przyjął trybu absolutnego, tryb myszy");
            return None;
        }
        let (x_max, y_max) = range(ctl, hw, fw);
        if !send(ctl, ENABLE) {
            return None;
        }
        let crc = !matches!(hw, Hw::V2 { .. }) && fw & FW_CRC != 0;
        let version = match hw {
            Hw::V2 { .. } => 2,
            Hw::V3 => 3,
            Hw::V4 => 4,
        };
        Some(Elantech {
            summary: format!("Elantech v{version}, firmware {fw:06x}, {x_max}x{y_max}{}", if crc { ", CRC" } else { "" }),
            hw,
            crc,
            y_max,
            packet: [0; 6],
            len: 0,
            slots: [None; SLOTS],
            head: None,
            gestures: Gestures::new(x_max as i64, y_max as i64),
            right: false,
        })
    }

    /// Bytes from the aux port. A packet that fails the signature check
    /// slides by one byte, which finds the packet boundary again.
    pub fn feed(&mut self, byte: u8) {
        self.packet[self.len] = byte;
        self.len += 1;
        if self.len < 6 {
            return;
        }
        if self.valid() {
            self.len = 0;
            self.packet();
        } else {
            self.packet.copy_within(1.., 0);
            self.len = 5;
        }
    }

    fn valid(&self) -> bool {
        let p = &self.packet;
        match self.hw {
            Hw::V2 { pressure: true } => p[0] & 0x0C == 0x04 && p[3] & 0x0F == 0x02,
            Hw::V2 { pressure: false } if p[0] & 0xC0 == 0x80 => p[0] & 0x0C == 0x0C && p[3] & 0x0E == 0x08,
            Hw::V2 { pressure: false } => p[0] & 0x3C == 0x3C && p[1] & 0xF0 == 0 && p[3] & 0x3E == 0x38 && p[4] & 0xF0 == 0,
            Hw::V3 => *p == V3_DEBOUNCE || self.v3_head().is_some(),
            Hw::V4 => (if self.crc { p[3] & 0x08 == 0 } else { p[3] & 0x1C == 0x10 }) && p[3] & 0x03 != 3,
        }
    }

    /// v3 packets come as head or tail; `Some(true)` is a head.
    fn v3_head(&self) -> Option<bool> {
        let p = &self.packet;
        if self.crc {
            match p[3] & 0x09 {
                0x08 => Some(true),
                0x09 => Some(false),
                _ => None,
            }
        } else if p[0] & 0x0C == 0x04 && p[3] & 0xCF == 0x02 {
            Some(true)
        } else if p[0] & 0x0C == 0x0C && p[3] & 0xCE == 0x0C {
            Some(false)
        } else {
            None
        }
    }

    /// The 12-bit position most packets carry in bytes 1, 2, 4 and 5.
    fn position(&self) -> (i32, i32) {
        let p = &self.packet;
        let x = (p[1] as i32 & 0x0F) << 8 | p[2] as i32;
        let y = (p[4] as i32 & 0x0F) << 8 | p[5] as i32;
        (x, self.y_max - y)
    }

    fn packet(&mut self) {
        let contacts = match self.hw {
            Hw::V2 { .. } => self.packet_v2(),
            Hw::V3 => match self.packet_v3() {
                Some(c) => c,
                None => return,
            },
            Hw::V4 => match self.packet_v4() {
                Some(c) => c,
                None => return,
            },
        };
        let p = self.packet;
        let right = p[0] & 0x02 != 0;
        if right != self.right {
            hw::input_push(INPUT_BTN, BTN_RIGHT, right as i32);
            self.right = right;
        }
        self.gestures.frame(&contacts, p[0] & 0x01 != 0, time::now_ms(), &mut |kind, code, value| {
            hw::input_push(kind, code, value);
        });
    }

    fn packet_v2(&self) -> Vec<Contact> {
        let p = &self.packet;
        match p[0] >> 6 {
            0 => Vec::new(),
            2 => {
                // two fingers: 9-bit positions, a quarter of the resolution
                let ax = ((p[0] as i32 & 0x10) << 4 | p[1] as i32) << 2;
                let ay = self.y_max - (((p[0] as i32 & 0x20) << 3 | p[2] as i32) << 2);
                let bx = ((p[3] as i32 & 0x10) << 4 | p[4] as i32) << 2;
                let by = self.y_max - (((p[3] as i32 & 0x20) << 3 | p[5] as i32) << 2);
                alloc::vec![Contact { id: 0, x: ax, y: ay }, Contact { id: 1, x: bx, y: by }]
            }
            n => same_place(n as i32, self.position()),
        }
    }

    fn packet_v3(&mut self) -> Option<Vec<Contact>> {
        if self.packet == V3_DEBOUNCE {
            return None;
        }
        let head = self.v3_head()?;
        let pos = self.position();
        Some(match self.packet[0] >> 6 {
            0 => Vec::new(),
            2 if head => {
                self.head = Some(pos);
                return None;
            }
            2 => {
                let (x, y) = self.head.take()?;
                alloc::vec![Contact { id: 0, x, y }, Contact { id: 1, x: pos.0, y: pos.1 }]
            }
            n => same_place(n as i32, pos),
        })
    }

    fn packet_v4(&mut self) -> Option<Vec<Contact>> {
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
                let pos = self.position();
                if let Some(s) = self.slots.get_mut(id) {
                    *s = Some(pos);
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
            _ => return None,
        }
        Some(
            self.slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| s.filter(|&(x, _)| x >= 0).map(|(x, y)| Contact { id: i as i32, x, y }))
                .collect(),
        )
    }
}

/// Fingers the pad counts but places at one point (three on v2/v3):
/// enough for the gesture engine to tell a swipe from a scroll.
fn same_place(n: i32, (x, y): (i32, i32)) -> Vec<Contact> {
    (0..n).map(|id| Contact { id, x, y }).collect()
}
