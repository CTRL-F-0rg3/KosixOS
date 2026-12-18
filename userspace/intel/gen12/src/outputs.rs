//! Gen12 display (display version 12 on Tiger Lake, 13 on Alder Lake-P /
//! Raptor Lake-P): ports, hot-plug state, EDID over GMBUS (HDMI/DVI) and
//! the DP AUX channel, and the planes the firmware left running.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use display::dp;
use intel_gfx::aux::{self, IntelAux};
use intel_gfx::gmbus;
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

/// Detects every port: hot-plug state, DPCD for DisplayPort, EDID.
pub fn detect(mmio: &Mmio, ports: &mut [Port]) {
    for p in ports.iter_mut() {
        p.connected = live_status(mmio, p);
        let mut aux = IntelAux { mmio, ctl: aux::DDI_AUX_CTL + p.ddi * 0x100 };
        if let Some(caps) = dp::Caps::read(&mut aux) {
            p.dp_caps = Some(caps);
            p.connected = true;
            if let Some(e) = dp::read_edid(&mut aux) {
                p.edid = Some(e);
                p.via = "DP AUX";
                continue;
            }
        }
        if let Some(e) = gmbus::edid(mmio, gmbus::BASE_PCH, p.gmbus_pin) {
            p.connected = true;
            p.edid = Some(e);
            p.via = "DDC (GMBUS)";
        }
    }
}

pub fn describe(ports: &[Port]) -> String {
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
