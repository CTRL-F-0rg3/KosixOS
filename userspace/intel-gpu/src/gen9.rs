use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::hw::Mmio;

const PIPE_STRIDE: usize = 0x1000;
const PIPECONF_A: usize = 0x70008;
const PIPESRC_A: usize = 0x6001C;
const PLANE_CTL_1_A: usize = 0x70180;
const PLANE_SURF_1_A: usize = 0x7019C;
const DDI_BUF_CTL_A: usize = 0x64000;
const DDI_STRIDE: usize = 0x100;
const SFUSE_STRAP: usize = 0xC2014;
const ENABLE: u32 = 1 << 31;
const PORT_NAMES: [&str; 5] = ["A", "B", "C", "D", "E"];

pub struct Pipe {
    pub index: usize,
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    pub plane: bool,
    pub surface: u32,
}

pub struct Port {
    pub name: &'static str,
    pub strapped: bool,
    pub enabled: bool,
}

pub fn pipes(mmio: &Mmio, count: usize) -> Vec<Pipe> {
    (0..count)
        .map(|i| {
            let off = i * PIPE_STRIDE;
            let src = mmio.read32(PIPESRC_A + off);
            Pipe {
                index: i,
                enabled: mmio.read32(PIPECONF_A + off) & ENABLE != 0,
                width: (src >> 16) + 1,
                height: (src & 0xFFFF) + 1,
                plane: mmio.read32(PLANE_CTL_1_A + off) & ENABLE != 0,
                surface: mmio.read32(PLANE_SURF_1_A + off) & !0xFFF,
            }
        })
        .collect()
}

pub fn ports(mmio: &Mmio) -> Vec<Port> {
    let strap = mmio.read32(SFUSE_STRAP);
    PORT_NAMES
        .iter()
        .enumerate()
        .map(|(i, &name)| Port {
            name,
            strapped: match i {
                0 => true,
                1..=3 => strap & (1 << (3 - i)) != 0,
                _ => false,
            },
            enabled: mmio.read32(DDI_BUF_CTL_A + i * DDI_STRIDE) & ENABLE != 0,
        })
        .collect()
}

pub fn describe(pipes: &[Pipe], ports: &[Port]) -> String {
    let mut s = String::new();
    for p in pipes {
        let name = (b'A' + p.index as u8) as char;
        if p.enabled {
            s.push_str(&format!("potok {name}: aktywny {}x{}, płaszczyzna 1 {} (GGTT 0x{:08x})\n", p.width, p.height, if p.plane { "włączona" } else { "wyłączona" }, p.surface));
        } else {
            s.push_str(&format!("potok {name}: wyłączony\n"));
        }
    }
    for p in ports {
        s.push_str(&format!("DDI {}: {}{}\n", p.name, if p.strapped { "obecny" } else { "brak w strap" }, if p.enabled { ", bufor włączony" } else { "" }));
    }
    s
}
