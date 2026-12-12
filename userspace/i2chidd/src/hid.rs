//! HID report descriptor parser: flattens the descriptor into fields with
//! their bit position inside the report, usage and enclosing collections.

use alloc::vec::Vec;

pub const PAGE_DESKTOP: u16 = 0x01;
pub const PAGE_BUTTON: u16 = 0x09;
pub const PAGE_DIGITIZER: u16 = 0x0D;

pub const USAGE_MOUSE: u16 = 0x02;
pub const USAGE_X: u16 = 0x30;
pub const USAGE_Y: u16 = 0x31;
pub const USAGE_WHEEL: u16 = 0x38;
pub const USAGE_TOUCHPAD: u16 = 0x05;
pub const USAGE_TIP_SWITCH: u16 = 0x42;
pub const USAGE_CONFIDENCE: u16 = 0x47;
pub const USAGE_CONTACT_ID: u16 = 0x51;
pub const USAGE_INPUT_MODE: u16 = 0x52;
pub const USAGE_CONTACT_COUNT: u16 = 0x54;
pub const USAGE_SURFACE_SWITCH: u16 = 0x57;
pub const USAGE_BUTTON_SWITCH: u16 = 0x58;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Input,
    Output,
    Feature,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub kind: Kind,
    pub report_id: u8,
    pub bit: u32,
    pub size: u32,
    pub page: u16,
    pub usage: u16,
    pub logical_min: i32,
    pub logical_max: i32,
    pub relative: bool,
    /// usage (page << 16 | usage) of the outermost application collection
    pub application: u32,
    /// index of the innermost logical/physical collection, for grouping
    /// the fields of one finger
    pub collection: u32,
}

impl Field {
    pub fn is(&self, page: u16, usage: u16) -> bool {
        self.page == page && self.usage == usage
    }

    pub fn extract(&self, report: &[u8]) -> Option<i32> {
        let mut v: u32 = 0;
        for i in 0..self.size.min(32) {
            let b = self.bit + i;
            let byte = *report.get((b / 8) as usize)?;
            v |= (((byte >> (b % 8)) & 1) as u32) << i;
        }
        if self.logical_min < 0 && self.size > 0 && self.size < 32 {
            let m = 1u32 << (self.size - 1);
            return Some((v ^ m).wrapping_sub(m) as i32);
        }
        Some(v as i32)
    }
}

pub struct Descriptor {
    pub fields: Vec<Field>,
}

#[derive(Clone, Copy, Default)]
struct Globals {
    page: u16,
    lmin: i32,
    lmax: i32,
    size: u32,
    count: u32,
    report_id: u8,
}

fn unsigned(data: &[u8]) -> u32 {
    data.iter().rev().fold(0u32, |acc, &b| acc << 8 | b as u32)
}

fn signed(data: &[u8]) -> i32 {
    match data.len() {
        1 => data[0] as i8 as i32,
        2 => i16::from_le_bytes([data[0], data[1]]) as i32,
        4 => i32::from_le_bytes([data[0], data[1], data[2], data[3]]),
        _ => 0,
    }
}

pub fn parse(desc: &[u8]) -> Descriptor {
    let mut fields = Vec::new();
    let mut g = Globals::default();
    let mut stack: Vec<Globals> = Vec::new();
    let mut usages: Vec<u32> = Vec::new();
    let mut usage_min: Option<u32> = None;
    let mut usage_max: Option<u32> = None;
    // bit offsets per (kind, report id)
    let mut offsets: Vec<(Kind, u8, u32)> = Vec::new();
    let mut collections: Vec<u32> = Vec::new();
    let mut application: u32 = 0;
    let mut collection_seq: u32 = 0;

    let mut i = 0;
    while i < desc.len() {
        let prefix = desc[i];
        if prefix == 0xFE {
            // long item
            let len = *desc.get(i + 1).unwrap_or(&0) as usize;
            i += 3 + len;
            continue;
        }
        let size = match prefix & 3 {
            3 => 4,
            n => n as usize,
        };
        if i + 1 + size > desc.len() {
            break;
        }
        let data = &desc[i + 1..i + 1 + size];
        let tag = prefix & 0xFC;
        let full_usage = |v: u32, size: usize, page: u16| if size == 4 { v } else { (page as u32) << 16 | v };
        match tag {
            // main items
            0x80 | 0x90 | 0xB0 => {
                let kind = match tag {
                    0x80 => Kind::Input,
                    0x90 => Kind::Output,
                    _ => Kind::Feature,
                };
                let flags = unsigned(data);
                let constant = flags & 1 != 0;
                let variable = flags & 2 != 0;
                let relative = flags & 4 != 0;
                let slot = match offsets.iter().position(|o| o.0 == kind && o.1 == g.report_id) {
                    Some(p) => p,
                    None => {
                        offsets.push((kind, g.report_id, if g.report_id != 0 { 8 } else { 0 }));
                        offsets.len() - 1
                    }
                };
                let mut list: Vec<u32> = usages.clone();
                if let (Some(lo), Some(hi)) = (usage_min, usage_max) {
                    let mut u = lo;
                    while u <= hi && list.len() < 256 {
                        list.push(u);
                        u += 1;
                    }
                }
                let base = offsets[slot].2;
                if !constant {
                    for n in 0..g.count {
                        let u = if variable {
                            list.get(n as usize).or(list.last()).copied().unwrap_or(0)
                        } else {
                            list.first().copied().unwrap_or(0)
                        };
                        fields.push(Field {
                            kind,
                            report_id: g.report_id,
                            bit: base + n * g.size,
                            size: if variable { g.size } else { g.size * g.count },
                            page: (u >> 16) as u16,
                            usage: u as u16,
                            logical_min: g.lmin,
                            logical_max: g.lmax,
                            relative,
                            application,
                            collection: *collections.last().unwrap_or(&0),
                        });
                        if !variable {
                            break;
                        }
                    }
                }
                offsets[slot].2 = base + g.size * g.count;
                usages.clear();
                usage_min = None;
                usage_max = None;
            }
            0xA0 => {
                // collection
                let u = usages.first().copied().unwrap_or(0);
                if collections.is_empty() {
                    application = u;
                }
                collection_seq += 1;
                collections.push(collection_seq);
                usages.clear();
                usage_min = None;
                usage_max = None;
            }
            0xC0 => {
                collections.pop();
                if collections.is_empty() {
                    application = 0;
                }
            }
            // global items
            0x04 => g.page = unsigned(data) as u16,
            0x14 => g.lmin = signed(data),
            0x24 => {
                g.lmax = if g.lmin < 0 { signed(data) } else { unsigned(data) as i32 };
            }
            0x74 => g.size = unsigned(data),
            0x84 => {
                g.report_id = unsigned(data) as u8;
            }
            0x94 => g.count = unsigned(data),
            0xA4 => stack.push(g),
            0xB4 => {
                if let Some(s) = stack.pop() {
                    g = s;
                }
            }
            // local items
            0x08 => usages.push(full_usage(unsigned(data), size, g.page)),
            0x18 => usage_min = Some(full_usage(unsigned(data), size, g.page)),
            0x28 => usage_max = Some(full_usage(unsigned(data), size, g.page)),
            _ => {}
        }
        i += 1 + size;
    }
    let _ = offsets;
    Descriptor { fields }
}

impl Descriptor {
    /// Size in bytes of report `id` of `kind`, report ID byte included.
    pub fn report_len(&self, kind: Kind, id: u8) -> usize {
        let bits = self
            .fields
            .iter()
            .filter(|f| f.kind == kind && f.report_id == id)
            .map(|f| f.bit + f.size)
            .max()
            .unwrap_or(0);
        bits.div_ceil(8) as usize
    }

    pub fn find(&self, kind: Kind, app: u32, page: u16, usage: u16) -> Option<&Field> {
        self.fields.iter().find(|f| f.kind == kind && f.application == app && f.is(page, usage))
    }
}

pub const fn app(page: u16, usage: u16) -> u32 {
    (page as u32) << 16 | usage as u32
}
