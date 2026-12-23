pub const A: u16 = 0x04;
pub const D: u16 = 0x07;
pub const E: u16 = 0x08;
pub const F: u16 = 0x09;
pub const L: u16 = 0x0F;
pub const Q: u16 = 0x14;
pub const R: u16 = 0x15;
pub const S: u16 = 0x16;
pub const T: u16 = 0x17;
pub const W: u16 = 0x1A;
pub const DIGIT_1: u16 = 0x1E;
pub const ENTER: u16 = 0x28;
pub const ESCAPE: u16 = 0x29;
pub const BACKSPACE: u16 = 0x2A;
pub const TAB: u16 = 0x2B;
pub const SPACE: u16 = 0x2C;
pub const RIGHT: u16 = 0x4F;
pub const LEFT: u16 = 0x50;
pub const DOWN: u16 = 0x51;
pub const UP: u16 = 0x52;

pub const SHIFT: u8 = wire::MOD_SHIFT;
pub const CTRL: u8 = wire::MOD_CTRL;
pub const ALT: u8 = wire::MOD_ALT;
pub const LOGO: u8 = wire::MOD_LOGO;

pub fn digit(n: usize) -> u16 {
    if n == 9 { 0x27 } else { DIGIT_1 + n as u16 }
}
