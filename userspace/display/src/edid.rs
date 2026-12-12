use alloc::string::String;
use alloc::vec::Vec;

use crate::cea::{self, Cea};
use crate::displayid::{self, DisplayId};
use crate::mode::{self, Mode, Source, Timing};

pub const BLOCK: usize = 128;
const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Short,
    Header,
    Checksum(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Interface {
    #[default]
    Unknown,
    Analog,
    Dvi,
    HdmiA,
    HdmiB,
    Mddi,
    DisplayPort,
}

impl Interface {
    pub fn name(&self) -> &'static str {
        match self {
            Interface::Unknown => "nieokreślony",
            Interface::Analog => "VGA (analogowy)",
            Interface::Dvi => "DVI",
            Interface::HdmiA => "HDMI-A",
            Interface::HdmiB => "HDMI-B",
            Interface::Mddi => "MDDI",
            Interface::DisplayPort => "DisplayPort",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Range {
    pub v_min: u16,
    pub v_max: u16,
    pub h_min_khz: u16,
    pub h_max_khz: u16,
    pub max_clock_mhz: u16,
}

#[derive(Clone, Debug, Default)]
pub struct Edid {
    pub manufacturer: String,
    pub product: u16,
    pub serial: u32,
    pub week: u8,
    pub year: u16,
    pub version: (u8, u8),
    pub interface: Interface,
    pub bpc: Option<u8>,
    pub width_cm: u8,
    pub height_cm: u8,
    pub gamma: Option<u16>,
    pub name: Option<String>,
    pub serial_text: Option<String>,
    pub range: Option<Range>,
    pub modes: Vec<Mode>,
    pub cea: Vec<Cea>,
    pub displayid: Vec<DisplayId>,
    pub extensions: u8,
}

pub fn checksum_ok(block: &[u8]) -> bool {
    block.len() >= BLOCK && block[..BLOCK].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0
}

pub fn detailed(d: &[u8], source: Source) -> Option<Mode> {
    let clock = u16::from_le_bytes([d[0], d[1]]) as u32 * 10;
    if clock == 0 {
        return None;
    }
    let ha = d[2] as u16 | ((d[4] as u16 & 0xF0) << 4);
    let hb = d[3] as u16 | ((d[4] as u16 & 0x0F) << 8);
    let va = d[5] as u16 | ((d[7] as u16 & 0xF0) << 4);
    let vb = d[6] as u16 | ((d[7] as u16 & 0x0F) << 8);
    let hfp = d[8] as u16 | ((d[11] as u16 & 0xC0) << 2);
    let hsw = d[9] as u16 | ((d[11] as u16 & 0x30) << 4);
    let vfp = (d[10] >> 4) as u16 | ((d[11] as u16 & 0x0C) << 2);
    let vsw = (d[10] & 0x0F) as u16 | ((d[11] as u16 & 0x03) << 4);
    let flags = d[17];
    let digital_sep = flags & 0x18 == 0x18;
    let h = Timing { active: ha, front_porch: hfp, sync: hsw, back_porch: hb.saturating_sub(hfp + hsw), positive: digital_sep && flags & 0x02 != 0 };
    let v = Timing { active: va, front_porch: vfp, sync: vsw, back_porch: vb.saturating_sub(vfp + vsw), positive: digital_sep && flags & 0x04 != 0 };
    Some(Mode::from_timings(clock, h, v, flags & 0x80 != 0, source))
}

fn text(d: &[u8]) -> String {
    let end = d.iter().position(|&b| b == 0x0A).unwrap_or(d.len());
    String::from_utf8_lossy(&d[..end]).trim().into()
}

fn standard(b0: u8, b1: u8, version: (u8, u8)) -> Option<Mode> {
    if (b0 == 0x01 && b1 == 0x01) || b0 == 0 {
        return None;
    }
    let w = (b0 as u16 + 31) * 8;
    let h = match b1 >> 6 {
        0 if version >= (1, 3) => w * 10 / 16,
        0 => w,
        1 => w * 3 / 4,
        2 => w * 4 / 5,
        _ => w * 9 / 16,
    };
    Some(Mode::simple(w, h, (b1 & 0x3F) as u32 + 60, Source::Standard))
}

fn push(modes: &mut Vec<Mode>, m: Mode) {
    if !modes.iter().any(|o| o.same_size(&m)) {
        modes.push(m);
    }
}

pub fn parse(data: &[u8]) -> Result<Edid, Error> {
    if data.len() < BLOCK {
        return Err(Error::Short);
    }
    if data[..8] != HEADER {
        return Err(Error::Header);
    }
    if !checksum_ok(data) {
        return Err(Error::Checksum(0));
    }
    let mut e = Edid::default();
    let id = u16::from_be_bytes([data[8], data[9]]);
    e.manufacturer = [(id >> 10) & 0x1F, (id >> 5) & 0x1F, id & 0x1F].iter().map(|c| (b'A' - 1 + *c as u8) as char).collect();
    e.product = u16::from_le_bytes([data[10], data[11]]);
    e.serial = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
    e.week = data[16];
    e.year = 1990 + data[17] as u16;
    e.version = (data[18], data[19]);
    let input = data[20];
    if input & 0x80 != 0 {
        e.bpc = match (input >> 4) & 7 {
            1 => Some(6),
            2 => Some(8),
            3 => Some(10),
            4 => Some(12),
            5 => Some(14),
            6 => Some(16),
            _ => None,
        };
        e.interface = match input & 0x0F {
            1 => Interface::Dvi,
            2 => Interface::HdmiA,
            3 => Interface::HdmiB,
            4 => Interface::Mddi,
            5 => Interface::DisplayPort,
            _ => Interface::Unknown,
        };
    } else {
        e.interface = Interface::Analog;
    }
    e.width_cm = data[21];
    e.height_cm = data[22];
    e.gamma = (data[23] != 0xFF).then_some(data[23] as u16 + 100);
    let mut modes = Vec::new();
    for (i, d) in data[54..126].chunks(18).enumerate() {
        if let Some(mut m) = detailed(d, Source::Detailed) {
            m.preferred = i == 0;
            m.vic = mode::vic_for(&m);
            push(&mut modes, m);
            continue;
        }
        match d[3] {
            0xFC => e.name = Some(text(&d[5..])),
            0xFF => e.serial_text = Some(text(&d[5..])),
            0xFD => {
                let off = d[4];
                let add = |v: u8, bit: u8| v as u16 + if off & bit != 0 { 255 } else { 0 };
                e.range = Some(Range { v_min: add(d[5], 1), v_max: add(d[6], 2), h_min_khz: add(d[7], 4), h_max_khz: add(d[8], 8), max_clock_mhz: d[9] as u16 * 10 });
            }
            0xFA => {
                for p in d[5..17].chunks(2) {
                    if let Some(m) = standard(p[0], p[1], e.version) {
                        push(&mut modes, m);
                    }
                }
            }
            _ => {}
        }
    }
    let est = u32::from_be_bytes([0, data[35], data[36], data[37]]);
    for (bit, (w, h, hz)) in mode::ESTABLISHED.iter().enumerate() {
        if est & (1 << (23 - bit)) != 0 {
            push(&mut modes, Mode::simple(*w, *h, *hz, Source::Established));
        }
    }
    for p in data[38..54].chunks(2) {
        if let Some(m) = standard(p[0], p[1], e.version) {
            push(&mut modes, m);
        }
    }
    e.extensions = data[126];
    for i in 1..=e.extensions as usize {
        let Some(block) = data.get(i * BLOCK..(i + 1) * BLOCK) else { break };
        if !checksum_ok(block) {
            return Err(Error::Checksum(i));
        }
        match block[0] {
            0x02 => {
                let c = cea::parse(block);
                for m in c.modes.iter() {
                    push(&mut modes, *m);
                }
                e.cea.push(c);
            }
            0x70 => {
                let d = displayid::parse(&block[1..127]);
                for m in d.modes.iter() {
                    push(&mut modes, *m);
                }
                e.displayid.push(d);
            }
            _ => {}
        }
    }
    e.modes = modes;
    Ok(e)
}

impl Edid {
    pub fn preferred(&self) -> Option<&Mode> {
        self.modes.iter().find(|m| m.preferred).or(self.modes.first())
    }

    pub fn is_hdmi(&self) -> bool {
        matches!(self.interface, Interface::HdmiA | Interface::HdmiB) || self.cea.iter().any(|c| c.hdmi.is_some())
    }

    pub fn diagonal_inches(&self) -> Option<u32> {
        if self.width_cm == 0 || self.height_cm == 0 {
            return None;
        }
        let (w, h) = (self.width_cm as f32, self.height_cm as f32);
        Some((libm_sqrt(w * w + h * h) / 2.54 + 0.5) as u32)
    }
}

fn libm_sqrt(v: f32) -> f32 {
    let mut x = if v > 1.0 { v / 2.0 } else { 1.0 };
    for _ in 0..12 {
        x = 0.5 * (x + v / x);
    }
    x
}
