use alloc::vec::Vec;

use crate::mode::Mode;

pub const DPCD_REV: u32 = 0x000;
pub const MAX_LINK_RATE: u32 = 0x001;
pub const MAX_LANE_COUNT: u32 = 0x002;
pub const MAX_DOWNSPREAD: u32 = 0x003;
pub const DOWNSTREAM_PRESENT: u32 = 0x005;
pub const TRAINING_AUX_RD_INTERVAL: u32 = 0x00E;
pub const SINK_COUNT: u32 = 0x200;
pub const LINK_BW_SET: u32 = 0x100;
pub const LANE_COUNT_SET: u32 = 0x101;
pub const TRAINING_PATTERN_SET: u32 = 0x102;
pub const TRAINING_LANE0_SET: u32 = 0x103;
pub const LANE0_1_STATUS: u32 = 0x202;
pub const LANE_ALIGN_STATUS: u32 = 0x204;
pub const ADJUST_REQUEST_LANE0_1: u32 = 0x206;
pub const SET_POWER: u32 = 0x600;

pub const RATE_RBR: u8 = 0x06;
pub const RATE_HBR: u8 = 0x0A;
pub const RATE_HBR2: u8 = 0x14;
pub const RATE_HBR3: u8 = 0x1E;

pub const DDC_EDID: u8 = 0x50;

const LANE_CR_DONE: u8 = 0x1;
const LANE_EQ_DONE: u8 = 0x2;
const LANE_SYMBOL_LOCKED: u8 = 0x4;
const INTERLANE_ALIGN_DONE: u8 = 0x1;
const MAX_LEVEL: u8 = 3;

pub trait Aux {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool;
    fn write(&mut self, addr: u32, data: &[u8]) -> bool;
    fn i2c_read(&mut self, dev: u8, offset: u8, buf: &mut [u8]) -> bool;
}

pub trait Phy {
    fn set_pattern(&mut self, pattern: u8);
    fn set_levels(&mut self, swing: &[u8], pre: &[u8]);
    fn configure(&mut self, rate: u8, lanes: u8);
    fn delay_us(&mut self, us: u32);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Caps {
    pub revision: u8,
    pub max_rate: u8,
    pub max_lanes: u8,
    pub tps3: bool,
    pub tps4: bool,
    pub enhanced_framing: bool,
    pub downspread: bool,
    pub branch: bool,
    pub aux_interval_us: u32,
}

impl Caps {
    pub fn read(aux: &mut dyn Aux) -> Option<Caps> {
        let mut b = [0u8; 16];
        if !aux.read(DPCD_REV, &mut b) {
            return None;
        }
        let interval = match b[0x0E] & 0x7F {
            0 => 400,
            n => n as u32 * 4000,
        };
        Some(Caps {
            revision: b[0],
            max_rate: b[1],
            max_lanes: b[2] & 0x1F,
            tps3: b[2] & 0x40 != 0,
            tps4: b[3] & 0x80 != 0,
            enhanced_framing: b[2] & 0x80 != 0,
            downspread: b[3] & 1 != 0,
            branch: b[5] & 1 != 0,
            aux_interval_us: interval,
        })
    }

    pub fn version(&self) -> (u8, u8) {
        (self.revision >> 4, self.revision & 0xF)
    }
}

pub fn rate_khz(code: u8) -> u32 {
    code as u32 * 270_000 / 10
}

pub fn rate_name(code: u8) -> &'static str {
    match code {
        RATE_RBR => "RBR 1.62 Gb/s",
        RATE_HBR => "HBR 2.7 Gb/s",
        RATE_HBR2 => "HBR2 5.4 Gb/s",
        RATE_HBR3 => "HBR3 8.1 Gb/s",
        _ => "niestandardowa",
    }
}

pub fn link_payload_kbps(rate: u8, lanes: u8) -> u64 {
    rate_khz(rate) as u64 * 10 * lanes as u64 * 8 / 10
}

pub fn mode_kbps(mode: &Mode, bpp: u8) -> u64 {
    mode.clock_khz as u64 * bpp as u64
}

pub fn pick_link(caps: &Caps, mode: &Mode, bpp: u8) -> Option<(u8, u8)> {
    let need = mode_kbps(mode, bpp);
    let rates: Vec<u8> = [RATE_RBR, RATE_HBR, RATE_HBR2, RATE_HBR3].into_iter().filter(|r| *r <= caps.max_rate).collect();
    for lanes in [1u8, 2, 4].into_iter().filter(|l| *l <= caps.max_lanes) {
        for &rate in rates.iter() {
            if link_payload_kbps(rate, lanes) >= need {
                return Some((rate, lanes));
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrainError {
    Aux,
    ClockRecovery,
    Equalization,
}

fn lane_status(aux: &mut dyn Aux, lanes: u8) -> Option<([u8; 4], u8, [u8; 2])> {
    let mut b = [0u8; 6];
    if !aux.read(LANE0_1_STATUS, &mut b) {
        return None;
    }
    let mut lane = [0u8; 4];
    for (i, l) in lane.iter_mut().enumerate().take(lanes as usize) {
        *l = (b[i / 2] >> ((i % 2) * 4)) & 0xF;
    }
    Some((lane, b[2], [b[4], b[5]]))
}

fn requested(adjust: [u8; 2], lanes: u8) -> ([u8; 4], [u8; 4]) {
    let mut swing = [0u8; 4];
    let mut pre = [0u8; 4];
    for i in 0..lanes as usize {
        let v = (adjust[i / 2] >> ((i % 2) * 4)) & 0xF;
        swing[i] = v & 3;
        pre[i] = (v >> 2) & 3;
    }
    (swing, pre)
}

fn write_levels(aux: &mut dyn Aux, phy: &mut dyn Phy, swing: &[u8; 4], pre: &[u8; 4], lanes: u8) -> bool {
    let n = lanes as usize;
    phy.set_levels(&swing[..n], &pre[..n]);
    let mut set = [0u8; 4];
    for i in 0..n {
        set[i] = swing[i] | (pre[i] << 3) | if swing[i] == MAX_LEVEL { 0x04 } else { 0 } | if pre[i] == MAX_LEVEL { 0x20 } else { 0 };
    }
    aux.write(TRAINING_LANE0_SET, &set[..n])
}

pub fn train(aux: &mut dyn Aux, phy: &mut dyn Phy, caps: &Caps, rate: u8, lanes: u8) -> Result<(), TrainError> {
    phy.configure(rate, lanes);
    let lane_set = lanes | if caps.enhanced_framing { 0x80 } else { 0 };
    if !aux.write(LINK_BW_SET, &[rate, lane_set]) {
        return Err(TrainError::Aux);
    }
    let (mut swing, mut pre) = ([0u8; 4], [0u8; 4]);
    phy.set_pattern(1);
    if !aux.write(TRAINING_PATTERN_SET, &[0x21]) || !write_levels(aux, phy, &swing, &pre, lanes) {
        return Err(TrainError::Aux);
    }
    let mut tries = 0;
    let mut last = [0xFFu8; 4];
    loop {
        phy.delay_us(100);
        let (lane, _, adjust) = lane_status(aux, lanes).ok_or(TrainError::Aux)?;
        if lane[..lanes as usize].iter().all(|l| l & LANE_CR_DONE != 0) {
            break;
        }
        let (s, p) = requested(adjust, lanes);
        if swing[..lanes as usize].contains(&MAX_LEVEL) || tries >= 5 {
            return Err(TrainError::ClockRecovery);
        }
        tries = if s == last { tries + 1 } else { 0 };
        last = s;
        (swing, pre) = (s, p);
        if !write_levels(aux, phy, &swing, &pre, lanes) {
            return Err(TrainError::Aux);
        }
    }
    let pattern = if caps.tps4 { 7 } else if caps.tps3 { 3 } else { 2 };
    phy.set_pattern(pattern);
    let reg = if pattern == 7 { pattern } else { pattern | 0x20 };
    if !aux.write(TRAINING_PATTERN_SET, &[reg]) {
        return Err(TrainError::Aux);
    }
    for _ in 0..6 {
        phy.delay_us(caps.aux_interval_us);
        let (lane, align, adjust) = lane_status(aux, lanes).ok_or(TrainError::Aux)?;
        let n = lanes as usize;
        if lane[..n].iter().any(|l| l & LANE_CR_DONE == 0) {
            return Err(TrainError::ClockRecovery);
        }
        if lane[..n].iter().all(|l| l & (LANE_EQ_DONE | LANE_SYMBOL_LOCKED) == LANE_EQ_DONE | LANE_SYMBOL_LOCKED) && align & INTERLANE_ALIGN_DONE != 0 {
            phy.set_pattern(0);
            aux.write(TRAINING_PATTERN_SET, &[0]);
            return Ok(());
        }
        (swing, pre) = requested(adjust, lanes);
        if !write_levels(aux, phy, &swing, &pre, lanes) {
            return Err(TrainError::Aux);
        }
    }
    phy.set_pattern(0);
    aux.write(TRAINING_PATTERN_SET, &[0]);
    Err(TrainError::Equalization)
}

pub fn read_edid(aux: &mut dyn Aux) -> Option<Vec<u8>> {
    let mut data = alloc::vec![0u8; 128];
    for off in (0..128).step_by(16) {
        if !aux.i2c_read(DDC_EDID, off as u8, &mut data[off..off + 16]) {
            return None;
        }
    }
    let ext = data[126] as usize;
    for block in 1..=ext.min(3) {
        let start = data.len();
        data.resize(start + 128, 0);
        for off in (0..128).step_by(16) {
            let addr = ((block * 128 + off) & 0xFF) as u8;
            if !aux.i2c_read(DDC_EDID, addr, &mut data[start + off..start + off + 16]) {
                return None;
            }
        }
    }
    Some(data)
}

pub fn set_power(aux: &mut dyn Aux, on: bool) -> bool {
    aux.write(SET_POWER, &[if on { 1 } else { 2 }])
}
