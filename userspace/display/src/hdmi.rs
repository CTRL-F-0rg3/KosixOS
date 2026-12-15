use crate::edid::Edid;
use crate::mode::Mode;

pub const TMDS_SCRAMBLE_KHZ: u32 = 340_000;
pub const HDMI14_MAX_KHZ: u32 = 340_000;
pub const DVI_SINGLE_MAX_KHZ: u32 = 165_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Rgb,
    Ycbcr444,
    Ycbcr422,
    Ycbcr420,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkError {
    NoClock,
    TooFast { needed_khz: u32, max_khz: u32 },
    NoScdc,
    DeepColor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link {
    pub tmds_char_khz: u32,
    pub tmds_bit_khz: u64,
    pub bpc: u8,
    pub encoding: Encoding,
    pub scrambling: bool,
    pub clock_ratio_40: bool,
    pub hdmi: bool,
}

pub fn tmds_rate(mode: &Mode, bpc: u8, encoding: Encoding) -> u32 {
    let base = if encoding == Encoding::Ycbcr420 { mode.clock_khz / 2 } else { mode.clock_khz };
    if encoding == Encoding::Ycbcr422 { base } else { (base as u64 * bpc as u64 / 8) as u32 }
}

pub fn sink_max_khz(edid: &Edid) -> u32 {
    let forum = edid.cea.iter().filter_map(|c| c.hdmi_forum).map(|f| f.max_tmds_char_mhz as u32 * 1000).max().unwrap_or(0);
    let vsdb = edid.cea.iter().filter_map(|c| c.hdmi).map(|h| h.max_tmds_mhz as u32 * 1000).max().unwrap_or(0);
    let range = edid.range.map_or(0, |r| r.max_clock_mhz as u32 * 1000);
    let fallback = if edid.is_hdmi() { HDMI14_MAX_KHZ } else { DVI_SINGLE_MAX_KHZ };
    [forum, vsdb, range].into_iter().max().filter(|v| *v > 0).unwrap_or(fallback)
}

fn deep_color_ok(edid: &Edid, bpc: u8) -> bool {
    let bits = edid.cea.iter().filter_map(|c| c.hdmi).map(|h| h.deep_color).fold(0, |a, b| a | b);
    match bpc {
        8 => true,
        10 => bits & 0x2 != 0,
        12 => bits & 0x4 != 0,
        16 => bits & 0x8 != 0,
        _ => false,
    }
}

pub fn plan(mode: &Mode, edid: &Edid, bpc: u8, encoding: Encoding) -> Result<Link, LinkError> {
    if mode.clock_khz == 0 {
        return Err(LinkError::NoClock);
    }
    let hdmi = edid.is_hdmi();
    if bpc != 8 && (!hdmi || !deep_color_ok(edid, bpc)) {
        return Err(LinkError::DeepColor);
    }
    let rate = tmds_rate(mode, bpc, encoding);
    let max = sink_max_khz(edid);
    if rate > max {
        return Err(LinkError::TooFast { needed_khz: rate, max_khz: max });
    }
    let scdc = edid.cea.iter().filter_map(|c| c.hdmi_forum).any(|f| f.scdc);
    let scrambling = rate > TMDS_SCRAMBLE_KHZ;
    if scrambling && !scdc {
        return Err(LinkError::NoScdc);
    }
    Ok(Link { tmds_char_khz: rate, tmds_bit_khz: rate as u64 * 10, bpc, encoding, scrambling, clock_ratio_40: scrambling, hdmi })
}

pub const SCDC_ADDR: u8 = 0x54;
pub const SCDC_SINK_VERSION: u8 = 0x01;
pub const SCDC_SOURCE_VERSION: u8 = 0x02;
pub const SCDC_TMDS_CONFIG: u8 = 0x20;
pub const SCDC_SCRAMBLER_STATUS: u8 = 0x21;
pub const SCDC_STATUS_FLAGS0: u8 = 0x40;

pub fn scdc_tmds_config(link: &Link) -> u8 {
    (link.scrambling as u8) | (link.clock_ratio_40 as u8) << 1
}
