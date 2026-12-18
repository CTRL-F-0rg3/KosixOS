//! The primary plane of every pipe: what the firmware (GOP/VBIOS) lit and
//! where in the GGTT its framebuffer sits. Register offsets are the same
//! from Gen4 to Gen12; Gen9 changed the plane control bits and the stride
//! unit.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::hw::Mmio;

use crate::platform::Platform;

const PIPE_STRIDE: usize = 0x1000;
const PIPECONF: usize = 0x70008;
const PIPESRC: usize = 0x6001C;
const PLANE_CTL: usize = 0x70180;
const PLANE_STRIDE: usize = 0x70188;
const PLANE_SURF: usize = 0x7019C;
const ENABLE: u32 = 1 << 31;
const DSPCNTR_TILED: u32 = 1 << 10;
const PLANE_CTL_TILING: u32 = 7 << 10;

pub struct Scanout {
    pub pipe: usize,
    pub width: u32,
    pub height: u32,
    /// bytes per row
    pub stride: u32,
    pub ggtt: u64,
    pub linear: bool,
}

impl Scanout {
    pub fn pipe_name(&self) -> char {
        (b'A' + self.pipe as u8) as char
    }
}

/// Enabled pipes with an enabled primary plane.
pub fn scanouts(mmio: &Mmio, p: &Platform) -> Vec<Scanout> {
    let base = p.display_base();
    let mut v = Vec::new();
    for pipe in 0..p.pipes {
        let off = base + pipe * PIPE_STRIDE;
        if mmio.read32(PIPECONF + off) & ENABLE == 0 {
            continue;
        }
        let ctl = mmio.read32(PLANE_CTL + off);
        if ctl & ENABLE == 0 {
            continue;
        }
        let src = mmio.read32(PIPESRC + off);
        let raw_stride = mmio.read32(PLANE_STRIDE + off);
        let (stride, linear) = if p.universal_planes() {
            ((raw_stride & 0x7FF) * 64, ctl & PLANE_CTL_TILING == 0)
        } else {
            (raw_stride & 0xFFC0, ctl & DSPCNTR_TILED == 0)
        };
        v.push(Scanout {
            pipe,
            width: (src >> 16) + 1,
            height: (src & 0xFFFF) + 1,
            stride,
            ggtt: (mmio.read32(PLANE_SURF + off) & !0xFFF) as u64,
            linear,
        });
    }
    v
}

pub fn describe(outs: &[Scanout]) -> String {
    if outs.is_empty() {
        return String::from("żaden potok nie wyświetla obrazu (oprogramowanie układowe nic nie włączyło)\n");
    }
    let mut s = String::new();
    for o in outs {
        s.push_str(&format!(
            "potok {}: {}x{}, stride {} B, GGTT 0x{:08x}{}\n",
            o.pipe_name(),
            o.width,
            o.height,
            o.stride,
            o.ggtt,
            if o.linear { "" } else { " (kafelkowy)" }
        ));
    }
    s
}
