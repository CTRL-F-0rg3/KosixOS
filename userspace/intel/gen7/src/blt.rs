//! The blitter (BCS) of Gen6/Gen7 in legacy ring-buffer mode. Everything
//! runs in the global GTT: the firmware's framebuffer is already mapped
//! there, client buffers get pages at the top of it, so one XY_SRC_COPY_BLT
//! copies a rectangle straight onto the screen. No contexts, no PPGTT.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use intel_gfx::plane::Scanout;
use intel_gfx::platform::{Family, Platform};
use intel_gfx::server::{Accel, Blit, flush_range};
use rt::hw::{Dma, Mmio, PciDev};
use rt::ipc::Shm;
use rt::time;

const FORCEWAKE_GEN6: usize = 0xA18C;
const FORCEWAKE_ACK_GEN6: usize = 0x13_0090;
const FORCEWAKE_MT: usize = 0xA188;
const FORCEWAKE_MT_ACK_IVB: usize = 0x13_0040;
const FORCEWAKE_ACK_HSW: usize = 0x13_0044;
const GFX_FLSH_CNTL: usize = 0x10_1008;

const BCS: usize = 0x22000;
const RING_TAIL: usize = BCS + 0x30;
const RING_HEAD: usize = BCS + 0x34;
const RING_START: usize = BCS + 0x38;
const RING_CTL: usize = BCS + 0x3C;
const RING_MI_MODE: usize = BCS + 0x9C;
const BCS_HWS_PGA: usize = 0x2_4080;
const RING_VALID: u32 = 1;
const STOP_RING: u32 = 1 << 8;
const HEAD_ADDR: u32 = 0x001F_FFFC;

const GMCH_CTRL: u8 = 0x50;
const PTE_VALID: u32 = 1;
const PTE_UNCACHED_SNB: u32 = 1 << 1;

const MI_NOOP: u32 = 0;
const MI_FLUSH_DW: u32 = (0x26 << 23) | 1;
const XY_SRC_COPY_BLT: u32 = (2 << 29) | (0x53 << 22) | 6;
const BLT_WRITE_RGBA: u32 = 3 << 20;
const BR13_32BPP: u32 = 3 << 24;
const ROP_COPY: u32 = 0xCC << 16;

const RING_BYTES: usize = 16 * 1024;
/// GGTT pages the driver may use, taken from the top of the GGTT.
const REGION_PAGES: u32 = 64 * 1024;
const WAIT_MS: u64 = 200;

#[derive(Debug)]
pub enum Error {
    Forcewake,
    NoGgtt,
    NoMemory,
    RingStart,
    Timeout,
    SelfTest,
}

pub struct Blitter {
    mmio: &'static Mmio,
    haswell: bool,
    /// offset of the PTE array in BAR0
    ptes: usize,
    next: u32,
    end: u32,
    ring: Dma,
    tail: usize,
    hws: Dma,
    sources: BTreeMap<u64, (Shm, u32)>,
    targets: Vec<Scanout>,
}

fn wait_bit(mmio: &Mmio, reg: usize, bit: u32) -> bool {
    let deadline = time::now_ms() + 50;
    while time::now_ms() < deadline {
        if mmio.read32(reg) & bit != 0 {
            return true;
        }
        time::sleep_ns(10_000);
    }
    false
}

/// Keeps the GT out of RC6 so the ring registers answer.
fn forcewake(mmio: &Mmio, family: Family) -> bool {
    let masked = (1 << 16) | 1;
    match family {
        Family::SandyBridge => {
            mmio.write32(FORCEWAKE_GEN6, 1);
            wait_bit(mmio, FORCEWAKE_ACK_GEN6, 1)
        }
        Family::Haswell => {
            mmio.write32(FORCEWAKE_MT, masked);
            wait_bit(mmio, FORCEWAKE_ACK_HSW, 1)
        }
        _ => {
            mmio.write32(FORCEWAKE_MT, masked);
            wait_bit(mmio, FORCEWAKE_MT_ACK_IVB, 1) || {
                mmio.write32(FORCEWAKE_GEN6, 1);
                wait_bit(mmio, FORCEWAKE_ACK_GEN6, 1)
            }
        }
    }
}

/// GGTT entries: the GTT size field of the graphics control register.
fn ggtt_entries(dev: &PciDev) -> u32 {
    let gmch = dev.read(GMCH_CTRL).unwrap_or(0);
    let mib = match (gmch >> 8) & 3 {
        1 => 1,
        2 => 2,
        _ => 0,
    };
    mib * 1024 * 1024 / 4
}

impl Blitter {
    pub fn new(dev: &PciDev, platform: &Platform, mmio: &'static Mmio, targets: Vec<Scanout>) -> Result<Blitter, Error> {
        if !forcewake(mmio, platform.family) {
            return Err(Error::Forcewake);
        }
        let entries = ggtt_entries(dev);
        // BAR0 = 2 MiB of registers followed by the PTEs
        let ptes = dev.bar_size[0] as usize / 2;
        if entries <= REGION_PAGES || ptes + entries as usize * 4 > dev.bar_size[0] as usize {
            return Err(Error::NoGgtt);
        }
        let ring = Dma::alloc(RING_BYTES).ok_or(Error::NoMemory)?;
        let hws = Dma::alloc(4096).ok_or(Error::NoMemory)?;
        let mut b = Blitter {
            mmio,
            haswell: platform.family == Family::Haswell,
            ptes,
            next: entries - REGION_PAGES,
            end: entries,
            ring,
            tail: 0,
            hws,
            sources: BTreeMap::new(),
            targets,
        };
        let ring_gtt = b.map_phys(b.ring.phys, RING_BYTES).ok_or(Error::NoGgtt)?;
        let hws_gtt = b.map_phys(b.hws.phys, 4096).ok_or(Error::NoGgtt)?;
        mmio.write32(RING_CTL, 0);
        mmio.write32(RING_HEAD, 0);
        mmio.write32(RING_TAIL, 0);
        mmio.write32(BCS_HWS_PGA, hws_gtt);
        mmio.write32(RING_START, ring_gtt);
        mmio.write32(RING_CTL, ((RING_BYTES as u32 - 4096) & 0x001F_F000) | RING_VALID);
        mmio.write32(RING_MI_MODE, STOP_RING << 16);
        if mmio.read32(RING_START) != ring_gtt || mmio.read32(RING_CTL) & RING_VALID == 0 {
            return Err(Error::RingStart);
        }
        b.self_test()?;
        Ok(b)
    }

    fn pte(&self, phys: u64) -> u32 {
        let low = (phys as u32) & 0xFFFF_F000;
        if self.haswell {
            low | ((phys >> 28) as u32 & 0x7F0) | PTE_VALID
        } else {
            low | ((phys >> 28) as u32 & 0xFF0) | PTE_VALID | PTE_UNCACHED_SNB
        }
    }

    /// Maps physically contiguous memory into the driver's GGTT region.
    fn map_phys(&mut self, phys: u64, len: usize) -> Option<u32> {
        let pages = len.div_ceil(4096) as u32;
        if self.next + pages > self.end {
            return None;
        }
        let first = self.next;
        self.next += pages;
        for i in 0..pages {
            self.mmio.write32(self.ptes + (first + i) as usize * 4, self.pte(phys + i as u64 * 4096));
        }
        let _ = self.mmio.read32(self.ptes + (first + pages - 1) as usize * 4);
        self.mmio.write32(GFX_FLSH_CNTL, 1);
        let _ = self.mmio.read32(GFX_FLSH_CNTL);
        Some(first * 4096)
    }

    /// Queues commands and waits until the ring has run them.
    fn submit(&mut self, cmds: &[u32]) -> Result<(), Error> {
        let bytes = cmds.len().next_multiple_of(2) * 4;
        if self.tail + bytes > RING_BYTES {
            while self.tail < RING_BYTES {
                self.ring.write32(self.tail, MI_NOOP);
                self.tail += 4;
            }
            flush_range(self.ring.virt, RING_BYTES);
            self.tail = 0;
        }
        let start = self.tail;
        for &c in cmds {
            self.ring.write32(self.tail, c);
            self.tail += 4;
        }
        if cmds.len() % 2 == 1 {
            self.ring.write32(self.tail, MI_NOOP);
            self.tail += 4;
        }
        flush_range(self.ring.virt + start, bytes);
        let tail = (self.tail % RING_BYTES) as u32;
        self.tail %= RING_BYTES;
        self.mmio.write32(RING_TAIL, tail);
        let deadline = time::now_ms() + WAIT_MS;
        while self.mmio.read32(RING_HEAD) & HEAD_ADDR != tail {
            if time::now_ms() > deadline {
                return Err(Error::Timeout);
            }
            time::sleep_ns(20_000);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn copy(&mut self, src: u32, src_pitch: u32, dst: u32, dst_pitch: u32, x: u32, y: u32, w: u32, h: u32) -> Result<(), Error> {
        let cmds = [
            XY_SRC_COPY_BLT | BLT_WRITE_RGBA,
            BR13_32BPP | ROP_COPY | dst_pitch,
            y << 16 | x,
            (y + h) << 16 | (x + w),
            dst,
            y << 16 | x,
            src_pitch,
            src,
            MI_FLUSH_DW,
            0,
            0,
        ];
        self.submit(&cmds)
    }

    /// Copies a pattern between two pages and checks it arrived.
    fn self_test(&mut self) -> Result<(), Error> {
        let src = Dma::alloc(4096).ok_or(Error::NoMemory)?;
        let dst = Dma::alloc(4096).ok_or(Error::NoMemory)?;
        for i in 0..1024 {
            src.write32(i * 4, 0x9E37_79B9u32.wrapping_mul(i as u32 + 1));
        }
        flush_range(src.virt, 4096);
        flush_range(dst.virt, 4096);
        let s = self.map_phys(src.phys, 4096).ok_or(Error::NoGgtt)?;
        let d = self.map_phys(dst.phys, 4096).ok_or(Error::NoGgtt)?;
        self.copy(s, 128, d, 128, 0, 0, 32, 32)?;
        flush_range(dst.virt, 4096);
        let same = (0..1024).all(|i| dst.read32(i * 4) == src.read32(i * 4));
        if same { Ok(()) } else { Err(Error::SelfTest) }
    }

    fn source(&mut self, id: u64, len: usize) -> Option<u32> {
        if let Some((_, gtt)) = self.sources.get(&id) {
            return Some(*gtt);
        }
        let shm = Shm::map(id, len)?;
        let gtt = self.map_phys(shm.phys()?, len)?;
        self.sources.insert(id, (shm, gtt));
        Some(gtt)
    }
}

impl Accel for Blitter {
    fn blit(&mut self, b: &Blit) -> bool {
        let Some(src) = self.source(b.shm, b.len) else { return false };
        if let Some((shm, _)) = self.sources.get(&b.shm) {
            b.flush(shm.addr);
        }
        for i in 0..self.targets.len() {
            let (gtt, tw, th, stride) = {
                let t = &self.targets[i];
                (t.ggtt as u32, t.width, t.height, t.stride)
            };
            if b.x >= tw || b.y >= th {
                continue;
            }
            let (w, h) = (b.w.min(tw - b.x), b.h.min(th - b.y));
            if self.copy(src, b.pitch(), gtt, stride, b.x, b.y, w, h).is_err() {
                return false;
            }
        }
        true
    }
}
