//! Connectors of Gen6/Gen7 boards. Sandy / Ivy Bridge drive HDMI, DVI,
//! DisplayPort, VGA and LVDS through the PCH (Cougar / Panther Point); the
//! CPU only has the eDP port A. Haswell moved everything to DDI A–E.

use alloc::string::String;
use alloc::vec::Vec;

use display::dp;
use intel_gfx::aux::{DDI_AUX_CTL, IntelAux, PCH_AUX_CTL};
use intel_gfx::connector::Connector;
use intel_gfx::gmbus;
use intel_gfx::platform::{Family, Platform};
use rt::hw::Mmio;

const ENABLE: u32 = 1 << 31;

const SDEISR: usize = 0xC4000;
const HOTPLUG_CRT: u32 = 1 << 19;
const HOTPLUG_B: u32 = 1 << 21;
const HOTPLUG_C: u32 = 1 << 22;
const HOTPLUG_D: u32 = 1 << 23;

const PCH_ADPA: usize = 0xE1100;
const PCH_LVDS: usize = 0xE1180;
const PCH_HDMI_B: usize = 0xE1140;
const PCH_DP_B: usize = 0xE4100;
const CPU_DP_A: usize = 0x64000;
const PORT_STRIDE_HDMI: usize = 0x10;
const PORT_STRIDE_DP: usize = 0x100;

const DDI_BUF_CTL: usize = 0x64000;
const SFUSE_STRAP: usize = 0xC2014;

// GMBUS pins on Cougar / Panther / Lynx Point
const PIN_VGA: u32 = 2;
const PIN_PANEL: u32 = 3;
const PIN_C: u32 = 4;
const PIN_B: u32 = 5;
const PIN_D: u32 = 6;

/// One place a monitor can be: how to probe it.
struct Probe {
    name: &'static str,
    /// AUX_CH_CTL of a DisplayPort
    aux: Option<usize>,
    pin: Option<u32>,
    /// the port register the firmware enabled, or a hot-plug bit
    lit: bool,
}

fn edid_over_dp(mmio: &Mmio, ctl: usize, c: &mut Connector) {
    let mut aux = IntelAux { mmio, ctl };
    if dp::Caps::read(&mut aux).is_some() {
        c.connected = true;
        if let Some(e) = dp::read_edid(&mut aux) {
            c.edid = Some(e);
            c.via = "DP AUX";
        }
    }
}

fn run(mmio: &Mmio, probes: Vec<Probe>) -> Vec<Connector> {
    probes
        .into_iter()
        .map(|p| {
            let mut c = Connector::new(String::from(p.name));
            if let Some(ctl) = p.aux {
                edid_over_dp(mmio, ctl, &mut c);
            }
            if c.edid.is_none()
                && let Some(pin) = p.pin
                && let Some(e) = gmbus::edid(mmio, gmbus::BASE_PCH, pin)
            {
                c.connected = true;
                c.edid = Some(e);
                c.via = "DDC (GMBUS)";
            }
            c.connected |= p.lit;
            c
        })
        .collect()
}

fn pch_probes(mmio: &Mmio) -> Vec<Probe> {
    let hpd = mmio.read32(SDEISR);
    let on = |reg: usize| mmio.read32(reg) & ENABLE != 0;
    let mut v = alloc::vec![
        Probe { name: "eDP A (CPU)", aux: Some(DDI_AUX_CTL), pin: None, lit: on(CPU_DP_A) },
        Probe { name: "LVDS", aux: None, pin: Some(PIN_PANEL), lit: on(PCH_LVDS) },
        Probe { name: "VGA", aux: None, pin: Some(PIN_VGA), lit: on(PCH_ADPA) || hpd & HOTPLUG_CRT != 0 },
    ];
    let ports = [("B", PIN_B, HOTPLUG_B), ("C", PIN_C, HOTPLUG_C), ("D", PIN_D, HOTPLUG_D)];
    for (i, (_, pin, bit)) in ports.iter().enumerate() {
        let hdmi_on = on(PCH_HDMI_B + i * PORT_STRIDE_HDMI);
        let dp_on = on(PCH_DP_B + i * PORT_STRIDE_DP);
        let name = ["port B (HDMI / DP)", "port C (HDMI / DP)", "port D (HDMI / DP)"][i];
        v.push(Probe { name, aux: Some(PCH_AUX_CTL + i * PORT_STRIDE_DP), pin: Some(*pin), lit: hdmi_on || dp_on || hpd & bit != 0 });
    }
    v
}

fn ddi_probes(mmio: &Mmio) -> Vec<Probe> {
    let strap = mmio.read32(SFUSE_STRAP);
    let on = |i: usize| mmio.read32(DDI_BUF_CTL + i * 0x100) & ENABLE != 0;
    let mut v = alloc::vec![Probe { name: "DDI A (eDP)", aux: Some(DDI_AUX_CTL), pin: None, lit: on(0) }];
    for (i, (name, pin)) in [("DDI B", PIN_B), ("DDI C", PIN_C), ("DDI D", PIN_D)].into_iter().enumerate() {
        let index = i + 1;
        if strap & (1 << (2 - i)) == 0 {
            continue;
        }
        v.push(Probe { name, aux: Some(DDI_AUX_CTL + index * 0x100), pin: Some(pin), lit: on(index) });
    }
    v.push(Probe { name: "DDI E (VGA)", aux: None, pin: Some(PIN_VGA), lit: on(4) });
    v
}

pub fn detect(mmio: &Mmio, p: &Platform) -> Vec<Connector> {
    let probes = if p.family == Family::Haswell { ddi_probes(mmio) } else { pch_probes(mmio) };
    run(mmio, probes)
}
