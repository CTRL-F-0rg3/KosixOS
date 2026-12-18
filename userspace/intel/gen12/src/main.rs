#![no_std]
#![no_main]

//! intel-gen12: driver for Intel Xe-LP integrated graphics (Tiger Lake,
//! Rocket Lake, Alder Lake, Raptor Lake). It
//!  - powers the display wells and detects monitors on every DDI (hot-plug
//!    state, DPCD, EDID over DP AUX or GMBUS),
//!  - brings up the blitter engine (execlists, PPGTT) and checks it with a
//!    self-test copy,
//!  - offers accelerated present (`gpu-accel` endpoint) to vgpu: client
//!    buffers are copied by the GPU straight into every scanout the
//!    firmware lit.
//!
//! Anything that fails leaves the CPU path in vgpu untouched. The driver
//! manager in sysd starts it only when such a GPU is present.

extern crate alloc;

mod gt;
mod outputs;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use intel_gfx::card::{self, Card};
use intel_gfx::platform::{Family, Platform};
use intel_gfx::plane;
use intel_gfx::server::{self, Accel, Blit};
use rt::hw::PciDev;
use rt::ipc::Shm;
use rt::println;

rt::entry!(main);

struct Target {
    gpu: u64,
    width: u32,
    height: u32,
    stride: u32,
}

/// A client buffer from vgpu, mapped here and in the PPGTT.
struct Source {
    shm: Shm,
    gpu: u64,
}

struct Gen12Accel {
    gt: gt::Gt,
    targets: Vec<Target>,
    sources: BTreeMap<u64, Source>,
}

impl Gen12Accel {
    fn source(&mut self, id: u64, len: usize) -> Option<&Source> {
        if !self.sources.contains_key(&id) {
            let shm = Shm::map(id, len)?;
            let phys = shm.phys()?;
            let pages = len.div_ceil(4096);
            let gpu = self.gt.ppgtt.map(pages, gt::Cache::WriteBack, &|i| phys + i as u64 * 4096)?;
            self.sources.insert(id, Source { shm, gpu });
        }
        self.sources.get(&id)
    }

}

impl Accel for Gen12Accel {
    fn blit(&mut self, b: &Blit) -> bool {
        let (x, y, w, h, pitch) = (b.x, b.y, b.w, b.h, b.pitch());
        let Some(src) = self.source(b.shm, b.len) else { return false };
        let src_gpu = src.gpu;
        b.flush(src.shm.addr);
        for t in 0..self.targets.len() {
            let (tg, tw, th, ts) = {
                let t = &self.targets[t];
                (t.gpu, t.width, t.height, t.stride)
            };
            if x >= tw || y >= th {
                continue;
            }
            let (cw, ch) = (w.min(tw - x), h.min(th - y));
            if let Err(e) = self.gt.copy(src_gpu, pitch, x, y, tg, ts, x, y, cw, ch) {
                println!("[intel-gpu] blit nieudany, przechodzę na CPU: {e:?}");
                return false;
            }
        }
        true
    }
}

/// Brings up a Gen12 card; returns the report text and, when the blitter
/// passed its self-test, the accelerator.
fn bring_up(dev: &PciDev, platform: &Platform) -> (String, Option<Gen12Accel>) {
    let mut s = String::new();
    let Some(family) = outputs::family(dev.device) else {
        return (String::from("Gen12: nieznany wariant wyświetlania\n"), None);
    };
    dev.enable(true, false, true);
    let Some(mmio) = (Card { dev: *dev, platform: *platform }).map() else {
        return (String::from("nie udało się zmapować GTTMMADR\n"), None);
    };

    let mut ports = outputs::ports(family);
    outputs::power_up(mmio, &ports);
    outputs::detect(mmio, &mut ports);
    let scanouts = plane::scanouts(mmio, platform);
    s.push_str(&outputs::describe(&ports));
    s.push_str(&plane::describe(&scanouts));
    for p in ports.iter().filter(|p| p.connected) {
        let name = p.edid.as_deref().and_then(|e| display::edid::parse(e).ok()).and_then(|e| e.name).unwrap_or_default();
        println!("[intel-gpu] {}: monitor {} ({})", p.name, name, p.via);
    }

    let mut gt = match gt::Gt::new(mmio, dev) {
        Ok(gt) => gt,
        Err(e) => {
            s.push_str(&format!("GT: inicjalizacja nieudana: {e:?}\n"));
            return (s, None);
        }
    };
    if let Err(e) = gt.self_test() {
        s.push_str(&format!("blitter: test nieudany: {e:?}\nakceleracja wyłączona, obraz przez CPU\n"));
        println!("[intel-gpu] blitter: test nieudany, zostaje CPU");
        return (s, None);
    }
    s.push_str(&format!("blitter BCS0: execlists + PPGTT, test kopiowania OK; GGTT {} MiB\n", gt.ggtt.size_bytes() >> 20));

    let mut targets = Vec::new();
    for o in scanouts.iter().filter(|o| o.linear && o.stride % 64 == 0) {
        let pages = (o.stride as usize * o.height as usize).div_ceil(4096);
        let ptes: Vec<u64> = (0..pages).map(|i| gt.ggtt.read_pte(mmio, o.ggtt + i as u64 * 4096)).collect();
        if ptes.iter().any(|p| p & 1 == 0) {
            continue;
        }
        let Some(gpu) = gt.ppgtt.map(pages, gt::Cache::Uncached, &|i| ptes[i] & 0x0000_7FFF_FFFF_F000) else { continue };
        targets.push(Target { gpu, width: o.width, height: o.height, stride: o.stride });
    }
    if targets.is_empty() {
        s.push_str("brak liniowego bufora ekranu do akceleracji\n");
        return (s, None);
    }
    s.push_str(&format!("akcelerowane wyświetlanie: {} ekran(y)\n", targets.len()));
    println!("[intel-gpu] blitter OK, akcelerowane wyświetlanie na {} ekranie(ach)", targets.len());
    (s, Some(Gen12Accel { gt, targets, sources: BTreeMap::new() }))
}

fn main() {
    let cards = card::find(|p| p.family == Family::Gen12);
    if cards.is_empty() {
        println!("[intel-gen12] brak karty Xe-LP (Tiger / Alder / Raptor Lake)");
        return;
    }
    let mut reports = Vec::new();
    let mut accel: Option<Gen12Accel> = None;
    for c in &cards {
        let mut r = c.header("intel-gen12");
        println!("[intel-gen12] {} ({}) @ {}", c.platform.name, format!("{:04x}", c.dev.device), c.dev.location());
        if accel.is_none() {
            let (text, a) = bring_up(&c.dev, &c.platform);
            r.push_str(&text);
            accel = a;
        }
        reports.push(r);
    }
    server::serve("intelgpu", server::tree(&reports), accel.as_mut().map(|a| a as &mut dyn Accel));
}
