use crate::cea::OUI_HDMI;
use crate::hdmi::Encoding;
use crate::mode::Mode;

pub const TYPE_VENDOR: u8 = 0x81;
pub const TYPE_AVI: u8 = 0x82;
pub const TYPE_SPD: u8 = 0x83;
pub const TYPE_AUDIO: u8 = 0x84;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet {
    pub bytes: [u8; 31],
    pub len: usize,
}

impl Packet {
    fn build(kind: u8, version: u8, payload: &[u8]) -> Packet {
        let mut bytes = [0u8; 31];
        let n = payload.len().min(27);
        bytes[0] = kind;
        bytes[1] = version;
        bytes[2] = n as u8;
        bytes[4..4 + n].copy_from_slice(&payload[..n]);
        let sum = bytes[..4 + n].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        bytes[3] = 0u8.wrapping_sub(sum);
        Packet { bytes, len: 4 + n }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    pub fn valid(&self) -> bool {
        self.as_bytes().iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Range {
    Default,
    Limited,
    Full,
}

pub fn avi(mode: &Mode, encoding: Encoding, range: Range) -> Packet {
    let y = match encoding {
        Encoding::Rgb => 0,
        Encoding::Ycbcr422 => 1,
        Encoding::Ycbcr444 => 2,
        Encoding::Ycbcr420 => 3,
    };
    let aspect = if mode.width as u32 * 9 == mode.height as u32 * 16 { 2 } else if mode.width as u32 * 3 == mode.height as u32 * 4 { 1 } else { 0 };
    let q = match range {
        Range::Default => 0,
        Range::Limited => 1,
        Range::Full => 2,
    };
    let mut p = [0u8; 13];
    p[0] = (y << 5) | 0x10 | 0x02;
    p[1] = (aspect << 4) | 0x08;
    p[2] = q << 2;
    p[3] = mode.vic & 0x7F;
    p[4] = 0;
    Packet::build(TYPE_AVI, 2, &p)
}

pub fn hdmi_vendor(hdmi_vic: u8) -> Packet {
    let mut p = [0u8; 5];
    p[0] = OUI_HDMI as u8;
    p[1] = (OUI_HDMI >> 8) as u8;
    p[2] = (OUI_HDMI >> 16) as u8;
    p[3] = if hdmi_vic != 0 { 0x20 } else { 0 };
    p[4] = hdmi_vic;
    Packet::build(TYPE_VENDOR, 1, &p)
}

pub fn hdmi_vic(mode: &Mode) -> u8 {
    let hz = (mode.refresh_mhz + 500) / 1000;
    match (mode.width, mode.height, hz) {
        (3840, 2160, 30) => 1,
        (3840, 2160, 25) => 2,
        (3840, 2160, 24) => 3,
        (4096, 2160, 24) => 4,
        _ => 0,
    }
}

pub fn audio(channels: u8) -> Packet {
    let mut p = [0u8; 10];
    p[0] = channels.saturating_sub(1) & 7;
    p[3] = match channels {
        0..=2 => 0x00,
        6 => 0x0B,
        8 => 0x13,
        _ => 0x00,
    };
    Packet::build(TYPE_AUDIO, 1, &p)
}

pub fn spd(vendor: &str, product: &str) -> Packet {
    let mut p = [0u8; 25];
    for (i, b) in vendor.bytes().take(8).enumerate() {
        p[i] = b;
    }
    for (i, b) in product.bytes().take(16).enumerate() {
        p[8 + i] = b;
    }
    p[24] = 0x09;
    Packet::build(TYPE_SPD, 1, &p)
}
