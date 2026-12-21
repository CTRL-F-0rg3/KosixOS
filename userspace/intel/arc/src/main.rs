#![no_std]
#![no_main]

//! intel-arc: driver for Intel discrete graphics: Iris Xe MAX (DG1), Arc A
//! (Alchemist, DG2) and Arc B (Battlemage). It reports the card, its VRAM
//! window, the ports with their monitors and the planes the GOP lit, under
//! `intelarc:` so it can run next to the integrated GPU's driver. The
//! picture stays on the CPU path of vgpu.

extern crate alloc;

use alloc::format;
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

const NAME: &str = "intel-arc";
/// Xe2 display (Battlemage) moved the AUX channels.
const XELPDP_AUX_CTL: usize = 0x16_F210;
const AUX_STRIDE: usize = 0x100;
const DDI_BUF_CTL: usize = 0x64000;
const ENABLE: u32 = 1 << 31;

/// A port: name, DDI index (for DDI_BUF_CTL), AUX channel and GMBUS pin.
struct Port {
    name: &'static str,
    ddi: usize,
    aux: usize,
    pin: u32,
}

const fn port(name: &'static str, ddi: usize, aux: usize, pin: u32) -> Port {
    Port { name, ddi, aux, pin }
}

fn handles(p: &Platform) -> bool {
    matches!(p.family, Family::Dg1 | Family::Dg2 | Family::Battlemage)
}

fn ports(p: &Platform) -> (usize, Vec<Port>) {
    match p.family {
        Family::Battlemage => (
            XELPDP_AUX_CTL,
            alloc::vec![
                port("DDI A", 0, 0, 1),
                port("DDI B", 1, 1, 2),
                port("DDI TC1", 4, 4, 9),
                port("DDI TC2", 5, 5, 10),
                port("DDI TC3", 6, 6, 11),
                port("DDI TC4", 7, 7, 12),
            ],
        ),
        Family::Dg2 => (
            DDI_AUX_CTL,
            alloc::vec![
                port("DDI A", 0, 0, 1),
                port("DDI B", 1, 1, 2),
                port("DDI C", 2, 2, 3),
                port("DDI D", 3, 3, 4),
                port("DDI TC1", 4, 4, 9),
            ],
        ),
        _ => (
            DDI_AUX_CTL,
            alloc::vec![
                port("DDI A", 0, 0, 1),
                port("DDI B", 1, 1, 2),
                port("DDI TC1", 3, 3, 9),
                port("DDI TC2", 4, 4, 10),
            ],
        ),
    }
}

fn detect(mmio: &Mmio, p: &Platform) -> Vec<Connector> {
    let (aux_base, list) = ports(p);
    list.into_iter()
        .map(|d| {
            let mut c = Connector::new(String::from(d.name));
            let mut aux = IntelAux { mmio, ctl: aux_base + d.aux * AUX_STRIDE };
            if dp::Caps::read(&mut aux).is_some() {
                c.connected = true;
                if let Some(e) = dp::read_edid(&mut aux) {
                    c.edid = Some(e);
                    c.via = "DP AUX";
                }
            }
            if c.edid.is_none()
                && let Some(e) = gmbus::edid(mmio, gmbus::BASE_PCH, d.pin)
            {
                c.connected = true;
                c.edid = Some(e);
                c.via = "DDC (GMBUS)";
            }
            c.connected |= mmio.read32(DDI_BUF_CTL + d.ddi * AUX_STRIDE) & ENABLE != 0;
            c
        })
        .collect()
}

fn report(c: &Card) -> String {
    let mut r = c.header(NAME);
    r.push_str(&format!("VRAM widoczne przez BAR2: {} MiB\n", c.dev.bar_size[card::APERTURE_BAR] >> 20));
    let Some(mmio) = c.map() else {
        r.push_str("nie udało się zmapować GTTMMADR\n");
        return r;
    };
    let connectors = detect(mmio, &c.platform);
    for k in connectors.iter().filter(|k| k.connected) {
        println!("[{NAME}] {}: monitor {} ({})", k.name, k.monitor_name().unwrap_or_default(), k.via);
    }
    r.push_str(&connector::describe(&connectors));
    r.push_str(&plane::describe(&plane::scanouts(mmio, &c.platform)));
    r.push_str("akceleracja: brak (obraz przez CPU w vgpu)\n");
    r
}

fn main() {
    let cards = card::find(handles);
    if cards.is_empty() {
        println!("[{NAME}] brak karty Intel Arc");
        return;
    }
    let reports: Vec<String> = cards
        .iter()
        .map(|c| {
            println!("[{NAME}] {} ({:04x}) @ {}", c.platform.name, c.dev.device, c.dev.location());
            report(c)
        })
        .collect();
    intel_gfx::server::serve("intelarc", intel_gfx::server::tree(&reports), None);
}
