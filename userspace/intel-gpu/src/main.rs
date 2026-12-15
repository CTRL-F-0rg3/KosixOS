#![no_std]
#![no_main]

//! intel-gpu: userspace driver for Intel integrated graphics.
//!
//! Every generation gets a report (`intelgpu:/card0`). On Gen12 (Tiger
//! Lake, Alder Lake, Raptor Lake) the driver also
//!  - powers the display wells and detects monitors on every DDI (hot-plug
//!    state, DPCD, EDID over DP AUX or GMBUS),
//!  - brings up the blitter engine (execlists, PPGTT) and checks it with a
//!    self-test copy,
//!  - offers accelerated present (`gpu-accel` endpoint) to vgpu: client
//!    buffers are copied by the GPU straight into every scanout the
//!    firmware lit.
//! Anything that fails leaves the CPU path in vgpu untouched.

extern crate alloc;

mod gen9;
mod gt;
mod outputs;
mod platform;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::gpu::{ACCEL_ENDPOINT, OP_ACCEL_BLIT, OP_ERR, OP_OK};
use rt::hw::{self, Mmio, PciDev};
use rt::ipc::{self, Endpoint, Shm};
use rt::println;
use rt::scheme::{Server, Tree};

rt::entry!(main);

const INTEL: u16 = 0x8086;
const CLASS_DISPLAY: u8 = 0x03;
const MMIO_BAR: usize = 0;
const APERTURE_BAR: usize = 2;
const DISPLAY_GENS: core::ops::RangeInclusive<u8> = 9..=12;

fn report(dev: &PciDev) -> String {
    let mut s = format!("karta: Intel {:04x}:{:04x} rev {} @ {}\n", dev.vendor, dev.device, dev.revision, dev.location());
    let Some(platform) = platform::identify(dev.device) else {
        s.push_str("platforma: nieznana — dodaj identyfikator do intel-gpu/src/platform.rs\n");
        return s;
    };
    s.push_str(&format!("platforma: {} (Gen{})\n", platform.name, platform.generation.0));
    s.push_str(&format!("GTTMMADR: {} KiB, aperture: {} MiB\n", dev.bar_size[MMIO_BAR] / 1024, dev.bar_size[APERTURE_BAR] >> 20));
    if !DISPLAY_GENS.contains(&platform.generation.0) {
        s.push_str("rejestry wyświetlania: ta generacja nie jest jeszcze opisana\n");
        return s;
    }
    dev.enable(true, false, false);
    match dev.map(MMIO_BAR) {
        Some(mmio) => s.push_str(&gen9::describe(&gen9::pipes(&mmio, platform.pipes), &gen9::ports(&mmio))),
        None => s.push_str("nie udało się zmapować GTTMMADR\n"),
    }
    s
}

/// A scanout the GPU writes into, mapped in the PPGTT.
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

struct Accel {
    gt: gt::Gt,
    targets: Vec<Target>,
    sources: BTreeMap<u64, Source>,
}

impl Accel {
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

    fn blit(&mut self, r: &[u64; 6]) -> bool {
        let (id, len, width) = (r[0], r[1] as usize, r[2] as u32);
        let (x, y) = (r[3] as u32, (r[3] >> 32) as u32);
        let (w, h) = (r[4] as u32, (r[4] >> 32) as u32);
        let pitch = width * 4;
        if pitch % 64 != 0 || (y as usize + h as usize) * pitch as usize > len {
            return false;
        }
        let Some(src) = self.source(id, len) else { return false };
        let src_gpu = src.gpu;
        // The CPU drew into a write-back mapping: push the rectangle out of
        // the CPU caches before the GPU reads it.
        let base = src.shm.addr;
        for row in y..y + h {
            let start = base + (row * pitch + x * 4) as usize;
            flush(start, (w * 4) as usize);
        }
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

fn flush(addr: usize, len: usize) {
    let mut p = addr & !63;
    while p < addr + len {
        unsafe { core::arch::x86_64::_mm_clflush(p as *const u8) };
        p += 64;
    }
    unsafe { core::arch::x86_64::_mm_mfence() };
}

/// Brings up a Gen12 card; returns the report text and, when the blitter
/// passed its self-test, the accelerator.
fn gen12(dev: &PciDev, platform: &platform::Platform) -> (String, Option<Accel>) {
    let mut s = String::new();
    let Some(family) = outputs::family(dev.device) else {
        return (String::from("Gen12: nieznany wariant wyświetlania\n"), None);
    };
    dev.enable(true, false, true);
    let Some(mmio) = dev.map(MMIO_BAR) else {
        return (String::from("nie udało się zmapować GTTMMADR\n"), None);
    };
    let mmio: &'static Mmio = Box::leak(Box::new(mmio));

    let mut ports = outputs::ports(family);
    outputs::power_up(mmio, &ports);
    outputs::detect(mmio, &mut ports);
    let scanouts = outputs::scanouts(mmio, platform.pipes);
    s.push_str(&outputs::describe(&ports, &scanouts));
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
    (s, Some(Accel { gt, targets, sources: BTreeMap::new() }))
}

fn main() {
    let mut tree = Tree::default();
    let mut list = String::new();
    let mut accel: Option<Accel> = None;
    for (i, dev) in hw::pci_devices().iter().filter(|d| d.vendor == INTEL && d.class == CLASS_DISPLAY).enumerate() {
        let mut r = report(dev);
        for line in r.lines().take(2) {
            println!("[intel-gpu] {line}");
        }
        if let Some(p) = platform::identify(dev.device) {
            if p.generation.0 == 12 && accel.is_none() {
                let (text, a) = gen12(dev, &p);
                r.push_str(&text);
                accel = a;
            }
        }
        list.push_str(&format!("card{i}\n"));
        tree.set(&format!("card{i}"), r);
    }
    if list.is_empty() {
        return;
    }
    tree.set("cards", list);
    let mut server = Server::default();
    let have_scheme = server.register("intelgpu").is_ok();
    let ep = accel.as_ref().and_then(|_| Endpoint::create(ACCEL_ENDPOINT).ok());
    loop {
        if have_scheme {
            server.serve_once(&mut [("intelgpu", &mut tree)], true);
        }
        match (&ep, accel.as_mut()) {
            (Some(ep), Some(a)) => {
                if let Some(msg) = ep.recv_timeout(20) {
                    let ok = msg.label == OP_ACCEL_BLIT && a.blit(&msg.regs);
                    ipc::reply(&msg.reply_to(if ok { OP_OK } else { OP_ERR }, &[]));
                }
            }
            _ => rt::time::sleep_ms(20),
        }
    }
}

