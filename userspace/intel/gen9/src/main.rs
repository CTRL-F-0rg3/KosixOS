#![no_std]
#![no_main]

//! intel-gen9: driver for Intel Gen8–Gen11 integrated graphics (Broadwell,
//! Skylake, Kaby / Coffee / Comet Lake, Apollo / Gemini Lake, Ice Lake,
//! Elkhart / Jasper Lake). It reports the DDI ports, the monitors on them
//! (DPCD and EDID over DP AUX, EDID over GMBUS for HDMI / DVI) and the
//! planes the firmware lit. The picture stays on the CPU path of vgpu.

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use display::dp;
use intel_gfx::aux::{DDI_AUX_CTL, IntelAux};
use intel_gfx::card::{self, Card};
use intel_gfx::connector::{self, Connector};
use intel_gfx::gmbus;
use intel_gfx::plane;
use intel_gfx::platform::{Family, Platform};
use rt::hw::Mmio;
use rt::println;

rt::entry!(main);

const DDI_BUF_CTL: usize = 0x64000;
const DDI_STRIDE: usize = 0x100;
const SFUSE_STRAP: usize = 0xC2014;
const ENABLE: u32 = 1 << 31;

/// A DDI: its name, AUX channel index and GMBUS pin (None: eDP only).
struct Ddi {
    name: &'static str,
    index: usize,
    pin: Option<u32>,
}

const fn ddi(name: &'static str, index: usize, pin: Option<u32>) -> Ddi {
    Ddi { name, index, pin }
}

fn handles(p: &Platform) -> bool {
    matches!(p.family, Family::Broadwell | Family::Gen9 | Family::Gen9Lp | Family::IceLake)
}

/// GMBUS pins follow the PCH: SPT/LPT (Broadwell, Skylake, Kaby Lake),
/// CNP (Coffee / Comet Lake), BXT (Apollo / Gemini Lake), ICP (Ice Lake).
fn ddis(p: &Platform) -> Vec<Ddi> {
    match p.family {
        Family::Gen9Lp => alloc::vec![ddi("DDI A (eDP)", 0, None), ddi("DDI B", 1, Some(1)), ddi("DDI C", 2, Some(2))],
        Family::IceLake => alloc::vec![
            ddi("DDI A", 0, Some(1)),
            ddi("DDI B", 1, Some(2)),
            ddi("DDI C", 2, Some(3)),
            ddi("DDI TC1", 3, Some(9)),
            ddi("DDI TC2", 4, Some(10)),
            ddi("DDI TC3", 5, Some(11)),
            ddi("DDI TC4", 6, Some(12)),
        ],
        _ if p.name == "Coffee Lake" || p.name == "Comet Lake" => alloc::vec![
            ddi("DDI A (eDP)", 0, None),
            ddi("DDI B", 1, Some(1)),
            ddi("DDI C", 2, Some(2)),
            ddi("DDI D", 3, Some(4)),
        ],
        _ => alloc::vec![ddi("DDI A (eDP)", 0, None), ddi("DDI B", 1, Some(5)), ddi("DDI C", 2, Some(4)), ddi("DDI D", 3, Some(6))],
    }
}

/// Broadwell–Comet Lake strap which of DDI B–D the board wired.
fn strapped(mmio: &Mmio, p: &Platform, index: usize) -> bool {
    if p.family == Family::IceLake || p.family == Family::Gen9Lp || index == 0 {
        return true;
    }
    mmio.read32(SFUSE_STRAP) & (1 << (3 - index)) != 0
}

fn detect(mmio: &Mmio, p: &Platform) -> Vec<Connector> {
    let mut list = Vec::new();
    for d in ddis(p) {
        if !strapped(mmio, p, d.index) {
            continue;
        }
        let mut c = Connector::new(String::from(d.name));
        let lit = mmio.read32(DDI_BUF_CTL + d.index * DDI_STRIDE) & ENABLE != 0;
        let mut aux = IntelAux { mmio, ctl: DDI_AUX_CTL + d.index * 0x100 };
        if dp::Caps::read(&mut aux).is_some() {
            c.connected = true;
            if let Some(e) = dp::read_edid(&mut aux) {
                c.edid = Some(e);
                c.via = "DP AUX";
            }
        }
        if c.edid.is_none()
            && let Some(pin) = d.pin
            && let Some(e) = gmbus::edid(mmio, gmbus::BASE_PCH, pin)
        {
            c.connected = true;
            c.edid = Some(e);
            c.via = "DDC (GMBUS)";
        }
        c.connected |= lit;
        list.push(c);
    }
    list
}

fn report(c: &Card) -> String {
    let mut r = c.header("intel-gen9");
    let Some(mmio) = c.map() else {
        r.push_str("nie udało się zmapować GTTMMADR\n");
        return r;
    };
    let connectors = detect(mmio, &c.platform);
    for k in connectors.iter().filter(|k| k.connected) {
        println!("[intel-gen9] {}: monitor {} ({})", k.name, k.monitor_name().unwrap_or_default(), k.via);
    }
    r.push_str(&connector::describe(&connectors));
    r.push_str(&plane::describe(&plane::scanouts(mmio, &c.platform)));
    r.push_str("akceleracja: brak (obraz przez CPU w vgpu)\n");
    r
}

fn main() {
    let cards = card::find(handles);
    if cards.is_empty() {
        println!("[intel-gen9] brak karty Gen8–Gen11");
        return;
    }
    let reports: Vec<String> = cards
        .iter()
        .map(|c| {
            println!("[intel-gen9] {} ({:04x}) @ {}", c.platform.name, c.dev.device, c.dev.location());
            report(c)
        })
        .collect();
    intel_gfx::server::serve("intelgpu", intel_gfx::server::tree(&reports), None);
}
