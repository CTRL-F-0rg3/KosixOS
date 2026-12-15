//! Gen12 display (display version 12 on Tiger Lake, 13 on Alder Lake-P /
//! Raptor Lake-P): ports, hot-plug state, EDID over GMBUS (HDMI/DVI) and
//! the DP AUX channel, and the planes the firmware left running.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use display::dp::{self, Aux};
use display::edid::{self, Edid};
use rt::hw::Mmio;
use rt::time;

// power wells (bits: request 2*i+1, state 2*i)
const PWR_WELL_CTL2: usize = 0x45404; // PW1..PW5 (driver)
const PWR_WELL_CTL_AUX2: usize = 0x45444;
const PWR_WELL_CTL_DDI2: usize = 0x45454;
const DC_STATE_EN: usize = 0x45504;

const SDEISR: usize = 0xC4000;
const SHOTPLUG_CTL_DDI: usize = 0xC4030;
const SHOTPLUG_CTL_TC: usize = 0xC4034;
const GEN11_DE_HPD_ISR: usize = 0x44470;

const GMBUS0: usize = 0xC5100;
const GMBUS1: usize = 0xC5104;
const GMBUS2: usize = 0xC5108;
const GMBUS3: usize = 0xC510C;
const GMBUS_SW_RDY: u32 = 1 << 30;
const GMBUS_CYCLE_WAIT: u32 = 1 << 25;
const GMBUS_CYCLE_INDEX: u32 = 1 << 26;
const GMBUS_CYCLE_STOP: u32 = 4 << 25;
const GMBUS_SW_CLR_INT: u32 = 1 << 31;
const GMBUS_HW_RDY: u32 = 1 << 11;
const GMBUS_SATOER: u32 = 1 << 10;
const GMBUS_HW_WAIT_PHASE: u32 = 1 << 14;
const GMBUS_ACTIVE: u32 = 1 << 9;

const DP_AUX_CH_CTL: usize = 0x64010;
const AUX_SEND_BUSY: u32 = 1 << 31;
const AUX_DONE: u32 = 1 << 30;
const AUX_TIME_OUT_ERROR: u32 = 1 << 28;
const AUX_TIME_OUT_MAX: u32 = 3 << 26;
const AUX_RECEIVE_ERROR: u32 = 1 << 25;

const PIPE_STRIDE: usize = 0x1000;
const PIPESRC: usize = 0x6001C;
const TRANSCONF: usize = 0x70008;
const PLANE_CTL: usize = 0x70180;
const PLANE_STRIDE: usize = 0x70188;
const PLANE_SURF: usize = 0x7019C;
const PLANE_ENABLE: u32 = 1 << 31;
const PLANE_TILING_MASK: u32 = 7 << 10;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Family {
    TigerLake,
    AlderLakeP,
    AlderLakeS,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PortKind {
    Combo,
    TypeC,
}

pub struct Port {
    pub name: String,
    pub kind: PortKind,
    /// index of the DDI / AUX channel / AUX power well
    pub ddi: usize,
    /// HPD pin index: combo ports count from 0, Type-C from 0 per TC port
    pub hpd: usize,
    pub gmbus_pin: u32,
    pub connected: bool,
    pub edid: Option<Vec<u8>>,
    pub via: &'static str,
    pub dp_caps: Option<dp::Caps>,
}

pub struct Scanout {
    pub pipe: usize,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub ggtt: u64,
    pub linear: bool,
}

pub fn family(device: u16) -> Option<Family> {
    match device {
        0x9A40..=0x9AFF | 0x4C80..=0x4C9F => Some(Family::TigerLake),
        0x46A0..=0x46DF | 0xA7A0..=0xA7FF | 0xA720..=0xA73F => Some(Family::AlderLakeP),
        0x4680..=0x469F | 0xA780..=0xA79F => Some(Family::AlderLakeS),
        _ => None,
    }
}

pub fn ports(f: Family) -> Vec<Port> {
    let mut v = Vec::new();
    let (combo, tc): (&[&str], usize) = match f {
        Family::TigerLake => (&["A", "B", "C"], 6),
        Family::AlderLakeP => (&["A", "B"], 4),
        Family::AlderLakeS => (&["A", "B", "C", "D", "E"], 0),
    };
    for (i, n) in combo.iter().enumerate() {
        v.push(Port {
            name: format!("DDI {n}"),
            kind: PortKind::Combo,
            ddi: i,
            hpd: i,
            gmbus_pin: i as u32 + 1,
            connected: false,
            edid: None,
            via: "",
            dp_caps: None,
        });
    }
    // Type-C DDIs come after the combo ones on TGL/ADL-P (DDI TC1 = index 3)
    for t in 0..tc {
        v.push(Port {
            name: format!("DDI TC{}", t + 1),
            kind: PortKind::TypeC,
            ddi: 3 + t,
            hpd: t,
            gmbus_pin: 9 + t as u32,
            connected: false,
            edid: None,
            via: "",
            dp_caps: None,
        });
    }
    v
}

fn power_well(mmio: &Mmio, reg: usize, index: usize) -> bool {
    let req = 1u32 << (2 * index + 1);
    let state = 1u32 << (2 * index);
    let v = mmio.read32(reg);
    if v & state != 0 {
        return true;
    }
    mmio.write32(reg, v | req);
    for _ in 0..100 {
        if mmio.read32(reg) & state != 0 {
            return true;
        }
        time::sleep_ns(20_000);
    }
    false
}

/// Turns on what detection needs: power wells 2..5, DDI IO and AUX wells,
/// hot-plug detection; disables DC5/DC6 so the wells stay up.
pub fn power_up(mmio: &Mmio, ports: &[Port]) {
    mmio.write32(DC_STATE_EN, mmio.read32(DC_STATE_EN) & !0x3);
    for pw in 1..5 {
        power_well(mmio, PWR_WELL_CTL2, pw);
    }
    let mut ddi_en = 0u32;
    let mut tc_en = 0u32;
    for p in ports {
        power_well(mmio, PWR_WELL_CTL_AUX2, p.ddi);
        power_well(mmio, PWR_WELL_CTL_DDI2, p.ddi);
        match p.kind {
            PortKind::Combo => ddi_en |= 1 << (4 * p.hpd + 3),
            PortKind::TypeC => tc_en |= 1 << (4 * p.hpd + 3),
        }
    }
    mmio.write32(SHOTPLUG_CTL_DDI, mmio.read32(SHOTPLUG_CTL_DDI) | ddi_en);
    mmio.write32(SHOTPLUG_CTL_TC, mmio.read32(SHOTPLUG_CTL_TC) | tc_en);
}

pub fn live_status(mmio: &Mmio, p: &Port) -> bool {
    let sde = mmio.read32(SDEISR);
    match p.kind {
        PortKind::Combo => sde & (1 << (16 + p.hpd)) != 0,
        PortKind::TypeC => {
            let de = mmio.read32(GEN11_DE_HPD_ISR);
            // legacy (south), DP alt mode or Thunderbolt (north)
            sde & (1 << (24 + p.hpd)) != 0 || de & (1 << (16 + p.hpd)) != 0 || de & (1 << p.hpd) != 0
        }
    }
}

// ------------------------------------------------------------------ GMBUS

fn gmbus_wait(mmio: &Mmio, bit: u32) -> Result<(), ()> {
    for _ in 0..500 {
        let st = mmio.read32(GMBUS2);
        if st & GMBUS_SATOER != 0 {
            return Err(());
        }
        if st & bit != 0 {
            return Ok(());
        }
        time::sleep_ns(20_000);
    }
    Err(())
}

fn gmbus_reset(mmio: &Mmio) {
    mmio.write32(GMBUS1, GMBUS_SW_CLR_INT);
    mmio.write32(GMBUS1, 0);
    mmio.write32(GMBUS0, 0);
}

/// Reads `len` bytes from DDC address `addr` starting at `offset`.
pub fn gmbus_read(mmio: &Mmio, pin: u32, addr: u8, offset: u8, len: usize) -> Option<Vec<u8>> {
    gmbus_reset(mmio);
    mmio.write32(GMBUS0, pin); // 100 kHz
    mmio.write32(
        GMBUS1,
        GMBUS_SW_RDY | GMBUS_CYCLE_INDEX | GMBUS_CYCLE_WAIT | (len as u32) << 16 | (offset as u32) << 8 | (addr as u32) << 1 | 1,
    );
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        if gmbus_wait(mmio, GMBUS_HW_RDY).is_err() {
            gmbus_reset(mmio);
            return None;
        }
        let v = mmio.read32(GMBUS3);
        for i in 0..4 {
            if out.len() < len {
                out.push((v >> (8 * i)) as u8);
            }
        }
    }
    let _ = gmbus_wait(mmio, GMBUS_HW_WAIT_PHASE);
    mmio.write32(GMBUS1, GMBUS_SW_RDY | GMBUS_CYCLE_STOP);
    for _ in 0..100 {
        if mmio.read32(GMBUS2) & GMBUS_ACTIVE == 0 {
            break;
        }
        time::sleep_ns(10_000);
    }
    mmio.write32(GMBUS0, 0);
    Some(out)
}

pub fn gmbus_edid(mmio: &Mmio, pin: u32) -> Option<Vec<u8>> {
    let mut data = gmbus_read(mmio, pin, dp::DDC_EDID, 0, 128)?;
    if data.len() < 128 || data[0..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        return None;
    }
    if data[126] >= 1 {
        if let Some(ext) = gmbus_read(mmio, pin, dp::DDC_EDID, 128, 128) {
            data.extend_from_slice(&ext);
        }
    }
    Some(data)
}

// --------------------------------------------------------------- DP AUX

pub struct IntelAux<'a> {
    pub mmio: &'a Mmio,
    pub ch: usize,
}

impl IntelAux<'_> {
    fn ctl(&self) -> usize {
        DP_AUX_CH_CTL + self.ch * 0x100
    }

    /// One AUX transaction; returns the reply (first byte = reply code).
    fn xfer(&mut self, msg: &[u8], reply_max: usize) -> Option<Vec<u8>> {
        for _attempt in 0..5 {
            for _ in 0..100 {
                if self.mmio.read32(self.ctl()) & AUX_SEND_BUSY == 0 {
                    break;
                }
                time::sleep_ns(10_000);
            }
            for (i, chunk) in msg.chunks(4).enumerate() {
                let mut w = 0u32;
                for (j, b) in chunk.iter().enumerate() {
                    w |= (*b as u32) << (24 - 8 * j);
                }
                self.mmio.write32(self.ctl() + 4 + i * 4, w);
            }
            let ctl = AUX_SEND_BUSY
                | AUX_DONE
                | AUX_TIME_OUT_ERROR
                | AUX_TIME_OUT_MAX
                | AUX_RECEIVE_ERROR
                | (msg.len() as u32) << 20
                | (32 - 1) << 5 // fast wake sync pulses
                | (32 - 1); // sync pulses
            self.mmio.write32(self.ctl(), ctl);
            let mut st = 0;
            for _ in 0..200 {
                st = self.mmio.read32(self.ctl());
                if st & AUX_SEND_BUSY == 0 {
                    break;
                }
                time::sleep_ns(10_000);
            }
            self.mmio.write32(self.ctl(), st | AUX_DONE | AUX_TIME_OUT_ERROR | AUX_RECEIVE_ERROR);
            if st & AUX_SEND_BUSY != 0 || st & AUX_TIME_OUT_ERROR != 0 {
                return None; // nothing on the other end
            }
            if st & AUX_RECEIVE_ERROR != 0 {
                time::sleep_ns(500_000);
                continue;
            }
            let n = (((st >> 20) & 0x1F) as usize).min(20).min(reply_max + 1);
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let w = self.mmio.read32(self.ctl() + 4 + (i / 4) * 4);
                out.push((w >> (24 - 8 * (i % 4))) as u8);
            }
            // AUX_DEFER / I2C_DEFER: try again
            if out.first().is_some_and(|r| r & 0xF0 == 0x20 || r & 0x0F == 0x02) {
                time::sleep_ns(500_000);
                continue;
            }
            return Some(out);
        }
        None
    }
}

impl Aux for IntelAux<'_> {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
        for (i, chunk) in buf.chunks_mut(16).enumerate() {
            let a = addr + (i * 16) as u32;
            let msg = [0x90 | ((a >> 16) & 0xF) as u8, (a >> 8) as u8, a as u8, (chunk.len() - 1) as u8];
            match self.xfer(&msg, chunk.len()) {
                Some(r) if r.first() == Some(&0) && r.len() > chunk.len() => chunk.copy_from_slice(&r[1..=chunk.len()]),
                _ => return false,
            }
        }
        true
    }

    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        for (i, chunk) in data.chunks(16).enumerate() {
            let a = addr + (i * 16) as u32;
            let mut msg = Vec::from([0x80 | ((a >> 16) & 0xF) as u8, (a >> 8) as u8, a as u8, (chunk.len() - 1) as u8]);
            msg.extend_from_slice(chunk);
            if !matches!(self.xfer(&msg, 0), Some(r) if r.first() == Some(&0)) {
                return false;
            }
        }
        true
    }

    fn i2c_read(&mut self, dev: u8, offset: u8, buf: &mut [u8]) -> bool {
        // I2C-over-AUX: write the offset (MOT), then read with MOT, then stop
        let write = [0x40, 0, dev, 0, offset];
        if !matches!(self.xfer(&write, 0), Some(r) if r.first().is_some_and(|c| c & 0xF0 == 0)) {
            return false;
        }
        let read = [0x50, 0, dev, (buf.len() - 1) as u8];
        let ok = match self.xfer(&read, buf.len()) {
            Some(r) if r.first() == Some(&0) && r.len() > buf.len() => {
                buf.copy_from_slice(&r[1..=buf.len()]);
                true
            }
            _ => false,
        };
        let _ = self.xfer(&[0x10, 0, dev], 0); // address-only read without MOT: stop
        ok
    }
}

/// Detects every port: hot-plug state, DPCD for DisplayPort, EDID.
pub fn detect(mmio: &Mmio, ports: &mut [Port]) {
    for p in ports.iter_mut() {
        p.connected = live_status(mmio, p);
        let mut aux = IntelAux { mmio, ch: p.ddi };
        if let Some(caps) = dp::Caps::read(&mut aux) {
            p.dp_caps = Some(caps);
            p.connected = true;
            if let Some(e) = dp::read_edid(&mut aux) {
                p.edid = Some(e);
                p.via = "DP AUX";
                continue;
            }
        }
        if let Some(e) = gmbus_edid(mmio, p.gmbus_pin) {
            p.connected = true;
            p.edid = Some(e);
            p.via = "DDC (GMBUS)";
        }
    }
}

pub fn scanouts(mmio: &Mmio, pipes: usize) -> Vec<Scanout> {
    let mut v = Vec::new();
    for pipe in 0..pipes {
        let off = pipe * PIPE_STRIDE;
        if mmio.read32(TRANSCONF + off) & (1 << 31) == 0 {
            continue;
        }
        let ctl = mmio.read32(PLANE_CTL + off);
        if ctl & PLANE_ENABLE == 0 {
            continue;
        }
        let src = mmio.read32(PIPESRC + off);
        v.push(Scanout {
            pipe,
            width: (src >> 16) + 1,
            height: (src & 0xFFFF) + 1,
            stride: (mmio.read32(PLANE_STRIDE + off) & 0x7FF) * 64,
            ggtt: (mmio.read32(PLANE_SURF + off) & !0xFFF) as u64,
            linear: ctl & PLANE_TILING_MASK == 0,
        });
    }
    v
}

pub fn describe(ports: &[Port], outs: &[Scanout]) -> String {
    let mut s = String::new();
    for p in ports {
        s.push_str(&format!("{}: ", p.name));
        if !p.connected {
            s.push_str("odłączony\n");
            continue;
        }
        match p.edid.as_deref().map(edid::parse) {
            Some(Ok(e)) => describe_edid(&mut s, &e, p),
            Some(Err(_)) => s.push_str("podłączony, EDID nieprawidłowy\n"),
            None => s.push_str("podłączony (brak EDID)\n"),
        }
    }
    for o in outs {
        s.push_str(&format!(
            "potok {}: {}x{}, stride {} B, GGTT 0x{:08x}{}\n",
            (b'A' + o.pipe as u8) as char,
            o.width,
            o.height,
            o.stride,
            o.ggtt,
            if o.linear { "" } else { " (kafelkowy)" }
        ));
    }
    s
}

fn describe_edid(s: &mut String, e: &Edid, p: &Port) {
    let name = e.name.clone().unwrap_or_else(|| format!("{} {:04x}", e.manufacturer, e.product));
    s.push_str(&format!("{} przez {}", name, p.via));
    if let Some(m) = e.preferred() {
        s.push_str(&format!(", natywnie {}x{} @ {}.{:03} Hz", m.width, m.height, m.refresh_mhz / 1000, m.refresh_mhz % 1000));
    }
    if let Some(c) = p.dp_caps {
        let (maj, min) = c.version();
        s.push_str(&format!(", DP {maj}.{min} {} x{}", dp::rate_name(c.max_rate), c.max_lanes));
    }
    s.push('\n');
}
