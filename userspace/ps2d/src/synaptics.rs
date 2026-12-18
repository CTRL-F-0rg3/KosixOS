//! Synaptics touchpads on PS/2 in absolute mode with W mode: position,
//! pressure and finger count (W = 0 two fingers, 1 three or more), so the
//! shared gesture engine can scroll, swipe and tap. Pads that cannot count
//! fingers scroll with one finger moving along the right edge.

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
const SET_RATE: u8 = 0xF3;
const ENABLE: u8 = 0xF4;

const QUERY_IDENTIFY: u8 = 0x00;
const QUERY_CAPABILITIES: u8 = 0x02;
const MAGIC: u8 = 0x47;
/// Rate value that turns the preceding special command into "set mode".
const RATE_SET_MODE: u8 = 0x14;

const MODE_ABSOLUTE: u8 = 1 << 7;
const MODE_HIGH_RATE: u8 = 1 << 6;
const MODE_NO_GESTURES: u8 = 1 << 2;
const MODE_W: u8 = 1 << 0;

const CAP_EXTENDED: u32 = 1 << 23;
const CAP_MULTI_FINGER: u32 = 1 << 1;

/// Pressure below this is a hovering or lifted finger.
const Z_TOUCH: u8 = 25;
// typical pad edges in Synaptics units
const X_RANGE: i64 = 4000;
const Y_RANGE: i64 = 3000;
/// Right edge strip of a pad without multi-finger reports, and how far a
/// finger there moves before it scrolls instead of pointing.
const EDGE_X: i32 = 5100;
const EDGE_START: i32 = 60;
const BTN_RIGHT: u16 = 1;

pub struct Synaptics {
    pub summary: String,
    multi_finger: bool,
    packet: [u8; 6],
    len: usize,
    gestures: Gestures,
    right: bool,
    edge: Option<(i32, bool)>,
}

/// Synaptics "special command": the argument goes out as four 2-bit
/// resolution settings, then `last` (status request or set rate).
fn special(ctl: &Controller, arg: u8) -> bool {
    if ctl.send(true, SET_SCALING_1_1) != Some(ACK) {
        return false;
    }
    (0..4).all(|i| ctl.send(true, SET_RESOLUTION) == Some(ACK) && ctl.send(true, (arg >> (6 - 2 * i)) & 3) == Some(ACK))
}

fn query(ctl: &Controller, arg: u8) -> Option<[u8; 3]> {
    if !special(ctl, arg) || ctl.send(true, STATUS_REQUEST) != Some(ACK) {
        return None;
    }
    Some([read_within(50)?, read_within(50)?, read_within(50)?])
}

impl Synaptics {
    /// After a reset: identifies the pad and switches it to absolute mode.
    pub fn init(ctl: &Controller) -> Option<Synaptics> {
        let id = query(ctl, QUERY_IDENTIFY)?;
        if id[1] != MAGIC {
            return None;
        }
        let caps = query(ctl, QUERY_CAPABILITIES).map_or(0, |c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32);
        let extended = caps & CAP_EXTENDED != 0;
        let mut mode = MODE_ABSOLUTE | MODE_HIGH_RATE | MODE_NO_GESTURES;
        if extended {
            mode |= MODE_W;
        }
        if !special(ctl, mode) || ctl.send(true, SET_RATE) != Some(ACK) || ctl.send(true, RATE_SET_MODE) != Some(ACK) {
            return None;
        }
        if ctl.send(true, ENABLE) != Some(ACK) {
            return None;
        }
        let multi_finger = extended && caps & CAP_MULTI_FINGER != 0;
        Some(Synaptics {
            summary: format!("Synaptics {}.{}, możliwości {caps:06x}, wiele palców: {}", id[2] & 0x0F, id[0], if multi_finger { "tak" } else { "nie" }),
            multi_finger,
            packet: [0; 6],
            len: 0,
            gestures: Gestures::new(X_RANGE, Y_RANGE),
            right: false,
            edge: None,
        })
    }

    pub fn feed(&mut self, byte: u8) {
        // resynchronise on the fixed bits of bytes 0 and 3
        if (self.len == 0 && byte & 0xC8 != 0x80) || (self.len == 3 && byte & 0xC8 != 0xC0) {
            self.len = 0;
            return;
        }
        self.packet[self.len] = byte;
        self.len += 1;
        if self.len == 6 {
            self.len = 0;
            self.emit();
        }
    }

    fn emit(&mut self) {
        let b = self.packet;
        let x = ((b[3] as i32 & 0x10) << 8) | ((b[1] as i32 & 0x0F) << 8) | b[4] as i32;
        let y = ((b[3] as i32 & 0x20) << 7) | ((b[1] as i32 & 0xF0) << 4) | b[5] as i32;
        let z = b[2];
        let w = ((b[0] & 0x30) >> 2) | ((b[0] & 0x04) >> 1) | ((b[3] & 0x04) >> 2);
        let mut fingers = match (z >= Z_TOUCH, w) {
            (false, _) => 0,
            (true, 0) if self.multi_finger => 2,
            (true, 1) if self.multi_finger => 3,
            (true, 2) => return, // extended packet (pass-through or second finger), not used
            _ => 1,
        };
        if !self.multi_finger {
            fingers = self.edge_scroll(fingers, x, y);
        }
        // Synaptics y grows upwards
        let contacts: Vec<Contact> = (0..fingers).map(|id| Contact { id, x, y: -y }).collect();
        let left = b[0] & 0x01 != 0 || (b[0] ^ b[3]) & 0x01 != 0;
        let right = b[0] & 0x02 != 0;
        if right != self.right {
            hw::input_push(INPUT_BTN, BTN_RIGHT, right as i32);
            self.right = right;
        }
        self.gestures.frame(&contacts, left, time::now_ms(), &mut |kind, code, value| {
            hw::input_push(kind, code, value);
        });
    }

    /// A touch that starts on the right edge and moves along it is
    /// reported as two fingers, which the gesture engine scrolls with.
    fn edge_scroll(&mut self, fingers: i32, x: i32, y: i32) -> i32 {
        if fingers != 1 {
            self.edge = None;
            return fingers;
        }
        let (start, scrolling) = self.edge.get_or_insert((if x >= EDGE_X { y } else { i32::MIN }, false));
        if *start != i32::MIN && (*scrolling || (y - *start).abs() >= EDGE_START) {
            *scrolling = true;
            return 2;
        }
        1
    }
}
