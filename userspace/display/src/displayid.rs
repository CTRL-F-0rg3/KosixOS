use alloc::vec::Vec;

use crate::mode::{Mode, Source, Timing};

#[derive(Clone, Debug, Default)]
pub struct DisplayId {
    pub version: u8,
    pub product_type: u8,
    pub modes: Vec<Mode>,
}

fn type1(d: &[u8], version2: bool) -> Option<Mode> {
    if d.len() < 20 {
        return None;
    }
    let raw = d[0] as u32 | (d[1] as u32) << 8 | (d[2] as u32) << 16;
    let clock = if version2 { raw + 1 } else { (raw + 1) * 10 };
    let w = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) + 1;
    let sync = |i: usize| u16::from_le_bytes([d[i], d[i + 1] & 0x7F]) + 1;
    let ha = w(4);
    let hb = w(6);
    let hfp = sync(8);
    let hsw = w(10);
    let va = w(12);
    let vb = w(14);
    let vfp = sync(16);
    let vsw = w(18);
    let h = Timing { active: ha, front_porch: hfp, sync: hsw, back_porch: hb.saturating_sub(hfp + hsw), positive: d[9] & 0x80 != 0 };
    let v = Timing { active: va, front_porch: vfp, sync: vsw, back_porch: vb.saturating_sub(vfp + vsw), positive: d[17] & 0x80 != 0 };
    let mut m = Mode::from_timings(clock, h, v, d[3] & 0x10 != 0, Source::DisplayId);
    m.preferred = d[3] & 0x80 != 0;
    Some(m)
}

pub fn parse(section: &[u8]) -> DisplayId {
    let mut id = DisplayId { version: section[0], product_type: section.get(2).copied().unwrap_or(0), ..DisplayId::default() };
    let len = (section.get(1).copied().unwrap_or(0) as usize + 4).min(section.len());
    let version2 = id.version >= 0x20;
    let mut i = 4;
    while i + 3 <= len {
        let tag = section[i];
        let blen = section[i + 2] as usize;
        let end = (i + 3 + blen).min(len);
        if tag == 0 && blen == 0 {
            break;
        }
        if (tag == 0x03 && !version2) || (tag == 0x22 && version2) {
            for t in section[i + 3..end].chunks(20) {
                if let Some(m) = type1(t, version2) {
                    id.modes.push(m);
                }
            }
        }
        i = end;
    }
    id
}
