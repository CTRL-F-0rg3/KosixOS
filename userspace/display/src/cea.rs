use alloc::vec::Vec;

use crate::edid::detailed;
use crate::mode::{self, Mode, Source};

pub const OUI_HDMI: u32 = 0x000C03;
pub const OUI_HDMI_FORUM: u32 = 0xC45DD8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Audio {
    pub format: u8,
    pub channels: u8,
    pub rates: u8,
    pub extra: u8,
}

impl Audio {
    pub fn format_name(&self) -> &'static str {
        match self.format {
            1 => "LPCM",
            2 => "AC-3",
            3 => "MPEG-1",
            4 => "MP3",
            5 => "MPEG-2",
            6 => "AAC LC",
            7 => "DTS",
            8 => "ATRAC",
            9 => "DSD",
            10 => "E-AC-3",
            11 => "DTS-HD",
            12 => "MAT (Dolby TrueHD)",
            13 => "DST",
            14 => "WMA Pro",
            _ => "inny",
        }
    }

    pub fn max_rate_khz(&self) -> u32 {
        const RATES: [u32; 7] = [32, 44, 48, 88, 96, 176, 192];
        (0..7).rev().find(|i| self.rates & (1 << i) != 0).map_or(0, |i| RATES[i])
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hdmi {
    pub physical: [u8; 4],
    pub ai: bool,
    pub deep_color: u8,
    pub dvi_dual: bool,
    pub max_tmds_mhz: u16,
    pub latency: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HdmiForum {
    pub version: u8,
    pub max_tmds_char_mhz: u16,
    pub scdc: bool,
    pub read_request: bool,
    pub lte_340_scramble: bool,
    pub max_frl_gbps: u8,
    pub dc_420: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hdr {
    pub eotf: u8,
    pub max_luminance: u8,
    pub max_frame_avg: u8,
    pub min_luminance: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Cea {
    pub revision: u8,
    pub underscan: bool,
    pub basic_audio: bool,
    pub ycbcr444: bool,
    pub ycbcr422: bool,
    pub native_dtds: u8,
    pub vics: Vec<u8>,
    pub audio: Vec<Audio>,
    pub speakers: u8,
    pub hdmi: Option<Hdmi>,
    pub hdmi_forum: Option<HdmiForum>,
    pub colorimetry: u16,
    pub hdr: Option<Hdr>,
    pub ycbcr420_vics: Vec<u8>,
    pub modes: Vec<Mode>,
}

fn oui(p: &[u8]) -> u32 {
    p[0] as u32 | (p[1] as u32) << 8 | (p[2] as u32) << 16
}

fn vendor(c: &mut Cea, p: &[u8]) {
    if p.len() < 3 {
        return;
    }
    match oui(p) {
        OUI_HDMI => {
            let mut h = Hdmi::default();
            if p.len() >= 5 {
                h.physical = [p[3] >> 4, p[3] & 0xF, p[4] >> 4, p[4] & 0xF];
            }
            if let Some(&f) = p.get(5) {
                h.ai = f & 0x80 != 0;
                h.deep_color = (f >> 3) & 0x0F;
                h.dvi_dual = f & 1 != 0;
            }
            if let Some(&t) = p.get(6) {
                h.max_tmds_mhz = t as u16 * 5;
            }
            if let Some(&f) = p.get(7) {
                h.latency = f & 0x80 != 0;
            }
            c.hdmi = Some(h);
        }
        OUI_HDMI_FORUM => {
            let mut f = HdmiForum { version: p.get(3).copied().unwrap_or(0), max_tmds_char_mhz: p.get(4).copied().unwrap_or(0) as u16 * 5, ..HdmiForum::default() };
            if let Some(&b) = p.get(5) {
                f.scdc = b & 0x80 != 0;
                f.read_request = b & 0x40 != 0;
                f.lte_340_scramble = b & 0x08 != 0;
            }
            if let Some(&b) = p.get(6) {
                f.max_frl_gbps = match b >> 4 {
                    1 => 9,
                    2 => 18,
                    3 => 24,
                    4 => 32,
                    5 => 40,
                    6 => 48,
                    _ => 0,
                };
                f.dc_420 = b & 7;
            }
            c.hdmi_forum = Some(f);
        }
        _ => {}
    }
}

fn extended(c: &mut Cea, p: &[u8]) {
    let Some((&tag, rest)) = p.split_first() else { return };
    match tag {
        5 if rest.len() >= 2 => c.colorimetry = rest[0] as u16 | (rest[1] as u16) << 8,
        6 if !rest.is_empty() => {
            c.hdr = Some(Hdr {
                eotf: rest[0],
                max_luminance: rest.get(2).copied().unwrap_or(0),
                max_frame_avg: rest.get(3).copied().unwrap_or(0),
                min_luminance: rest.get(4).copied().unwrap_or(0),
            });
        }
        14 => c.ycbcr420_vics.extend(rest.iter().map(|v| v & 0x7F)),
        _ => {}
    }
}

pub fn parse(block: &[u8]) -> Cea {
    let mut c = Cea { revision: block[1], ..Cea::default() };
    let dtd = (block[2] as usize).min(127);
    if c.revision >= 2 {
        let f = block[3];
        c.underscan = f & 0x80 != 0;
        c.basic_audio = f & 0x40 != 0;
        c.ycbcr444 = f & 0x20 != 0;
        c.ycbcr422 = f & 0x10 != 0;
        c.native_dtds = f & 0x0F;
    }
    let mut i = 4;
    while c.revision >= 3 && i < dtd {
        let tag = block[i] >> 5;
        let len = (block[i] & 0x1F) as usize;
        let end = (i + 1 + len).min(dtd);
        let p = &block[i + 1..end];
        match tag {
            1 => c.audio.extend(p.as_chunks::<3>().0.iter().map(|s| Audio { format: (s[0] >> 3) & 0xF, channels: (s[0] & 7) + 1, rates: s[1] & 0x7F, extra: s[2] })),
            2 => {
                for &svd in p {
                    let code = if (129..=192).contains(&svd) { svd & 0x7F } else { svd };
                    c.vics.push(code);
                    if let Some(mut m) = mode::vic(code) {
                        m.preferred = (129..=192).contains(&svd);
                        c.modes.push(m);
                    }
                }
            }
            3 => vendor(&mut c, p),
            4 => c.speakers = p.first().copied().unwrap_or(0),
            7 => extended(&mut c, p),
            _ => {}
        }
        i = end;
    }
    if dtd >= 4 {
        let mut off = dtd;
        while off + 18 <= 127 {
            if let Some(mut m) = detailed(&block[off..off + 18], Source::Cea) {
                m.vic = mode::vic_for(&m);
                c.modes.push(m);
            }
            off += 18;
        }
    }
    c
}
