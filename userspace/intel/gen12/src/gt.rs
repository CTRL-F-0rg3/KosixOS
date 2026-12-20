//! Gen12 GT (Tiger Lake / Alder Lake / Raptor Lake integrated graphics):
//! forcewake, global GTT, a 4-level per-process GTT, and command submission
//! through execlists on the blitter engine BCS0.
//!
//! The layout of the logical ring context, the command encodings and the
//! submission sequence follow the public Intel PRMs (Vol. 2 command
//! reference, Vol. 7/8 GT programming) and what the i915 driver and Mesa
//! (iris, genxml) do on these parts; the code itself is written for this
//! system's userspace driver model.

use alloc::vec::Vec;
use core::arch::x86_64::{_mm_clflush, _mm_mfence};

use rt::hw::{Dma, Mmio, PciDev};
use rt::time;

// --------------------------------------------------------------- registers

const FORCEWAKE_RENDER: usize = 0xA278;
const FORCEWAKE_ACK_RENDER: usize = 0x0D84;
const FORCEWAKE_GT: usize = 0xA188;
const FORCEWAKE_ACK_GT: usize = 0x13_0044;
const GFX_FLSH_CNTL: usize = 0x10_1008;
const GEN12_PAT_INDEX: usize = 0x4800;

const BCS0: usize = 0x22000;
const RING_TAIL: usize = 0x030;
const RING_HEAD: usize = 0x034;
const RING_IPEHR: usize = 0x068;
const RING_ACTHD: usize = 0x074;
const RING_HWS_PGA: usize = 0x080;
const RING_HWSTAM: usize = 0x098;
const RING_MI_MODE: usize = 0x09C;
const RING_EIR: usize = 0x0B0;
const RING_ESR: usize = 0x0B8;
const RING_MODE: usize = 0x29C;
const RING_CONTEXT_STATUS_PTR: usize = 0x3A0;
const RING_EXECLIST_SQ: usize = 0x510;
const RING_EXECLIST_CONTROL: usize = 0x550;

const STOP_RING: u32 = 1 << 8;
const GEN11_GFX_DISABLE_LEGACY_MODE: u32 = 1 << 3;

fn masked_enable(bits: u32) -> u32 {
    bits << 16 | bits
}

fn masked_disable(bits: u32) -> u32 {
    bits << 16
}

// ---------------------------------------------------------------- commands

const MI_NOOP: u32 = 0;
const MI_LRI_FORCE_POSTED: u32 = 1 << 12;
const MI_LRI_CS_MMIO: u32 = 1 << 19;
const MI_BATCH_BUFFER_END: u32 = 0x0A << 23;
const MI_USE_GGTT: u32 = 1 << 22;

fn mi_lri(count: u32) -> u32 {
    (0x22 << 23) | (2 * count - 1) | MI_LRI_FORCE_POSTED | MI_LRI_CS_MMIO
}

fn mi_store_dword_ggtt() -> u32 {
    (0x20 << 23) | MI_USE_GGTT | 2
}

fn mi_flush_dw() -> u32 {
    (0x26 << 23) | 2
}

/// XY_FAST_COPY_BLT, both surfaces linear, 32 bpp.
const XY_FAST_COPY_BLT: u32 = (2 << 29) | (0x42 << 22) | 8;
const FAST_COPY_32BPP: u32 = 3 << 24;

// ------------------------------------------------------------- page tables

const PTE_PRESENT: u64 = 1;
const PTE_RW: u64 = 1 << 1;
/// PAT index 3 (programmed uncached below): bits PWT and PCD.
const PTE_PAT_UC: u64 = (1 << 3) | (1 << 4);

/// Cache behaviour for PPGTT mappings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cache {
    /// CPU-written buffers: coherent with the CPU caches through the LLC.
    WriteBack,
    /// Scanout: the display engine does not snoop.
    Uncached,
}

fn flush_range(addr: usize, len: usize) {
    let mut p = addr & !63;
    while p < addr + len {
        unsafe { _mm_clflush(p as *const u8) };
        p += 64;
    }
    unsafe { _mm_mfence() };
}

pub struct Ggtt {
    ptes: usize, // offset of the PTE array inside BAR0
    entries: u64,
    next: u64,
}

pub struct Ppgtt {
    pml4: Dma,
    tables: Vec<Dma>,
    next_va: u64,
}

impl Ppgtt {
    fn new() -> Option<Ppgtt> {
        let pml4 = Dma::alloc(4096)?;
        Some(Ppgtt { pml4, tables: Vec::new(), next_va: 1 << 32 })
    }

    fn entry_of(table_virt: usize, index: usize) -> *mut u64 {
        (table_virt + index * 8) as *mut u64
    }

    /// Next level table under `table`, created on demand.
    fn child(&mut self, table_virt: usize, index: usize) -> Option<usize> {
        let e = Self::entry_of(table_virt, index);
        let v = unsafe { core::ptr::read_volatile(e) };
        if v & PTE_PRESENT != 0 {
            let phys = v & 0x000F_FFFF_FFFF_F000;
            return self.tables.iter().find(|t| t.phys == phys).map(|t| t.virt);
        }
        let t = Dma::alloc(4096)?;
        unsafe { core::ptr::write_volatile(e, t.phys | PTE_PRESENT | PTE_RW) };
        flush_range(e as usize, 8);
        let virt = t.virt;
        self.tables.push(t);
        Some(virt)
    }

    /// Maps `pages` pages (physical addresses from `phys_of`) at a fresh
    /// GPU virtual address and returns it.
    pub fn map(&mut self, pages: usize, cache: Cache, phys_of: &dyn Fn(usize) -> u64) -> Option<u64> {
        // keep mappings 2 MiB aligned so they never share a page table
        let va = self.next_va;
        self.next_va += (pages as u64 * 4096).div_ceil(1 << 21) * (1 << 21) + (1 << 21);
        for i in 0..pages {
            let a = va + i as u64 * 4096;
            let l4 = self.pml4.virt;
            let l3 = self.child(l4, ((a >> 39) & 511) as usize)?;
            let l2 = self.child(l3, ((a >> 30) & 511) as usize)?;
            let l1 = self.child(l2, ((a >> 21) & 511) as usize)?;
            let e = Self::entry_of(l1, ((a >> 12) & 511) as usize);
            let pat = if cache == Cache::Uncached { PTE_PAT_UC } else { 0 };
            unsafe { core::ptr::write_volatile(e, phys_of(i) | PTE_PRESENT | PTE_RW | pat) };
            flush_range(e as usize, 8);
        }
        Some(va)
    }
}

pub struct Gt {
    mmio: &'static Mmio,
    pub ggtt: Ggtt,
    pub ppgtt: Ppgtt,
    hwsp: Dma,
    hwsp_ggtt: u32,
    ring: Dma,
    ring_ggtt: u32,
    ring_tail: usize,
    ctx: Dma,
    ctx_ggtt: u32,
    first_submit: bool,
    seqno: u32,
}

const RING_SIZE: usize = 16 * 1024;
const CTX_PAGES: usize = 5; // per-process HWSP + register state
const HWS_SEQNO: usize = 0x40 * 4;
const HWS_CSB_WRITE: usize = 0x2F * 4;
// dword indices of values inside the register state page (gen12 xcs layout)
const CTX_CONTEXT_CONTROL: usize = 0x03;
const CTX_RING_HEAD: usize = 0x05;
const CTX_RING_TAIL: usize = 0x07;
const CTX_RING_START: usize = 0x09;
const CTX_RING_CTL: usize = 0x0B;
const CTX_BB_STATE: usize = 0x11;
const CTX_PDP0_UDW: usize = 0x31;
const CTX_PDP0_LDW: usize = 0x33;

#[derive(Debug)]
#[allow(dead_code)] // fields are read through Debug in the report
pub enum GtError {
    NoMemory,
    Forcewake,
    Hang(alloc::string::String),
}

impl Ggtt {
    fn probe(dev: &PciDev, bar_len: usize) -> Ggtt {
        // GMCH_CTRL: GGMS (bits 7:6) = GGTT size in MiB as a power of two
        let gmch = dev.read(0x50).unwrap_or(0) & 0xFFFF;
        let ggms = (gmch >> 6) & 3;
        let bytes = if ggms == 0 { 2 << 20 } else { 1u64 << (20 + ggms) };
        let entries = bytes / 8;
        // the firmware framebuffer and other early users live low: allocate
        // from the upper half
        Ggtt { ptes: bar_len / 2, entries, next: entries / 2 }
    }

    pub fn size_bytes(&self) -> u64 {
        self.entries * 4096
    }

    fn alloc(&mut self, pages: u64) -> Option<u64> {
        if self.next + pages > self.entries {
            return None;
        }
        let first = self.next;
        self.next += pages;
        Some(first)
    }

    pub fn read_pte(&self, mmio: &Mmio, gpu_addr: u64) -> u64 {
        mmio.read64(self.ptes + (gpu_addr >> 12) as usize * 8)
    }

    fn map(&mut self, mmio: &Mmio, dma: &Dma) -> Option<u32> {
        let pages = dma.len.div_ceil(4096) as u64;
        let first = self.alloc(pages)?;
        for i in 0..pages {
            mmio.write64(self.ptes + (first + i) as usize * 8, (dma.phys + i * 4096) | PTE_PRESENT);
        }
        let _ = mmio.read64(self.ptes + (first + pages - 1) as usize * 8);
        mmio.write32(GFX_FLSH_CNTL, 1);
        let _ = mmio.read32(GFX_FLSH_CNTL);
        let addr = first * 4096;
        (addr <= u32::MAX as u64).then_some(addr as u32)
    }
}

fn forcewake(mmio: &Mmio, req: usize, ack: usize) -> bool {
    mmio.write32(req, masked_enable(1));
    let deadline = time::now_ms() + 50;
    while time::now_ms() < deadline {
        if mmio.read32(ack) & 1 != 0 {
            return true;
        }
        time::sleep_ns(10_000);
    }
    false
}

impl Gt {
    pub fn new(mmio: &'static Mmio, dev: &PciDev) -> Result<Gt, GtError> {
        // Keep render and GT power wells awake while the driver runs.
        if !forcewake(mmio, FORCEWAKE_RENDER, FORCEWAKE_ACK_RENDER) || !forcewake(mmio, FORCEWAKE_GT, FORCEWAKE_ACK_GT) {
            return Err(GtError::Forcewake);
        }
        // PPAT: 0 WB, 1 WC, 2 WT, 3 UC, 4..7 WB (as i915 sets it up)
        for (i, v) in [3u32, 1, 2, 0, 3, 3, 3, 3].iter().enumerate() {
            mmio.write32(GEN12_PAT_INDEX + i * 4, *v);
        }
        let mut ggtt = Ggtt::probe(dev, mmio.len);
        let ppgtt = Ppgtt::new().ok_or(GtError::NoMemory)?;
        let hwsp = Dma::alloc(4096).ok_or(GtError::NoMemory)?;
        let ring = Dma::alloc(RING_SIZE).ok_or(GtError::NoMemory)?;
        let ctx = Dma::alloc(CTX_PAGES * 4096).ok_or(GtError::NoMemory)?;
        let hwsp_ggtt = ggtt.map(mmio, &hwsp).ok_or(GtError::NoMemory)?;
        let ring_ggtt = ggtt.map(mmio, &ring).ok_or(GtError::NoMemory)?;
        let ctx_ggtt = ggtt.map(mmio, &ctx).ok_or(GtError::NoMemory)?;
        let mut gt = Gt { mmio, ggtt, ppgtt, hwsp, hwsp_ggtt, ring, ring_ggtt, ring_tail: 0, ctx, ctx_ggtt, first_submit: true, seqno: 0 };
        gt.init_engine();
        gt.init_context();
        Ok(gt)
    }

    fn reg(&self, off: usize) -> u32 {
        self.mmio.read32(BCS0 + off)
    }

    fn set_reg(&self, off: usize, v: u32) {
        self.mmio.write32(BCS0 + off, v)
    }

    fn init_engine(&mut self) {
        self.set_reg(RING_HWSTAM, 0xFFFF_FFFF);
        self.set_reg(RING_MODE, masked_enable(GEN11_GFX_DISABLE_LEGACY_MODE));
        self.set_reg(RING_MI_MODE, masked_disable(STOP_RING));
        self.set_reg(RING_HWS_PGA, self.hwsp_ggtt);
        let _ = self.reg(RING_HWS_PGA);
        // context status buffer: 12 entries, pointers reset to the last one
        let reset = 11u32;
        self.set_reg(RING_CONTEXT_STATUS_PTR, 0xFFFF << 16 | reset << 8 | reset);
        self.hwsp32_set(HWS_CSB_WRITE, reset);
    }

    fn hwsp32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.hwsp.virt + off) as *const u32) }
    }

    fn hwsp32_set(&self, off: usize, v: u32) {
        unsafe { core::ptr::write_volatile((self.hwsp.virt + off) as *mut u32, v) };
        flush_range(self.hwsp.virt + off, 4);
    }

    fn state(&self) -> *mut u32 {
        (self.ctx.virt + 4096) as *mut u32
    }

    fn state_set(&self, dw: usize, v: u32) {
        unsafe { core::ptr::write_volatile(self.state().add(dw), v) };
    }

    /// Register state of a fresh logical ring context for a gen12 copy
    /// engine: two LRI blocks (ring registers, then timestamp + PDPs),
    /// closed with MI_BATCH_BUFFER_END as for a restore-inhibited context.
    fn init_context(&mut self) {
        let base = BCS0 as u32;
        let first: [u32; 13] = [0x244, 0x034, 0x030, 0x038, 0x03C, 0x168, 0x140, 0x110, 0x1C0, 0x1C4, 0x1C8, 0x180, 0x2B4];
        let second: [u32; 9] = [0x3A8, 0x28C, 0x288, 0x284, 0x280, 0x27C, 0x278, 0x274, 0x270];
        let mut dw = 0usize;
        self.state_set(dw, MI_NOOP);
        dw += 1;
        self.state_set(dw, mi_lri(first.len() as u32));
        dw += 1;
        for r in first {
            self.state_set(dw, base + r);
            self.state_set(dw + 1, 0);
            dw += 2;
        }
        for _ in 0..5 {
            self.state_set(dw, MI_NOOP);
            dw += 1;
        }
        self.state_set(dw, mi_lri(second.len() as u32));
        dw += 1;
        for r in second {
            self.state_set(dw, base + r);
            self.state_set(dw + 1, 0);
            dw += 2;
        }
        self.state_set(dw, MI_BATCH_BUFFER_END | 1);

        // inhibit synchronous switches, allow saving, skip the first restore
        let ctl = masked_enable(1 << 3) | masked_disable(1 << 2) | masked_enable(1 << 0);
        self.state_set(CTX_CONTEXT_CONTROL, ctl);
        self.state_set(CTX_RING_HEAD, 0);
        self.state_set(CTX_RING_TAIL, 0);
        self.state_set(CTX_RING_START, self.ring_ggtt);
        self.state_set(CTX_RING_CTL, ((RING_SIZE as u32 - 4096) & 0x1F_F000) | 1);
        self.state_set(CTX_BB_STATE, 1 << 5);
        let pml4 = self.ppgtt.pml4.phys;
        self.state_set(CTX_PDP0_UDW, (pml4 >> 32) as u32);
        self.state_set(CTX_PDP0_LDW, pml4 as u32);
        flush_range(self.ctx.virt, self.ctx.len);
    }

    fn descriptor(&self) -> u64 {
        const VALID: u64 = 1;
        const LEGACY_64B: u64 = 3 << 3;
        const PRIVILEGE: u64 = 1 << 8;
        const SW_CTX_ID: u64 = 1 << 37;
        self.ctx_ggtt as u64 | VALID | LEGACY_64B | PRIVILEGE | SW_CTX_ID
    }

    fn emit(&mut self, cmds: &[u32]) {
        let bytes = cmds.len() * 4;
        if self.ring_tail + bytes > RING_SIZE - 8 {
            while self.ring_tail < RING_SIZE {
                unsafe { core::ptr::write_volatile((self.ring.virt + self.ring_tail) as *mut u32, MI_NOOP) };
                self.ring_tail += 4;
            }
            flush_range(self.ring.virt, RING_SIZE);
            self.ring_tail = 0;
        }
        let start = self.ring_tail;
        for &c in cmds {
            unsafe { core::ptr::write_volatile((self.ring.virt + self.ring_tail) as *mut u32, c) };
            self.ring_tail += 4;
        }
        if !self.ring_tail.is_multiple_of(8) {
            unsafe { core::ptr::write_volatile((self.ring.virt + self.ring_tail) as *mut u32, MI_NOOP) };
            self.ring_tail += 4;
        }
        flush_range(self.ring.virt + start, self.ring_tail - start);
    }

    /// Submits what was emitted and waits for the trailing seqno write.
    fn submit_and_wait(&mut self, timeout_ms: u64) -> Result<(), GtError> {
        self.seqno = self.seqno.wrapping_add(1);
        let s = self.seqno;
        let hws = self.hwsp_ggtt + HWS_SEQNO as u32;
        self.emit(&[mi_flush_dw(), 0, 0, 0, mi_store_dword_ggtt(), hws, 0, s]);
        let csb_before = self.hwsp32(HWS_CSB_WRITE);

        self.state_set(CTX_RING_TAIL, self.ring_tail as u32);
        if !self.first_submit {
            // a saved context: restore it normally from now on
            self.state_set(CTX_CONTEXT_CONTROL, masked_enable(1 << 3) | masked_disable(1 << 2) | masked_disable(1 << 0));
        }
        flush_range(self.ctx.virt + 4096, 64);
        self.first_submit = false;

        let desc = self.descriptor();
        self.set_reg(RING_EXECLIST_SQ, desc as u32);
        self.set_reg(RING_EXECLIST_SQ + 4, (desc >> 32) as u32);
        self.set_reg(RING_EXECLIST_CONTROL, 1);

        let deadline = time::now_ms() + timeout_ms;
        loop {
            flush_range(self.hwsp.virt + HWS_SEQNO, 4);
            if self.hwsp32(HWS_SEQNO) == s {
                break;
            }
            if time::now_ms() > deadline {
                return Err(GtError::Hang(self.diagnose()));
            }
            core::hint::spin_loop();
        }
        // Let the engine finish saving the context before we touch the
        // image again: wait for the next context-status event.
        let deadline = time::now_ms() + 5;
        loop {
            flush_range(self.hwsp.virt + HWS_CSB_WRITE, 4);
            if self.hwsp32(HWS_CSB_WRITE) != csb_before || time::now_ms() > deadline {
                break;
            }
            core::hint::spin_loop();
        }
        time::sleep_ns(20_000);
        Ok(())
    }

    pub fn diagnose(&self) -> alloc::string::String {
        alloc::format!(
            "BCS0 head=0x{:x} tail=0x{:x} acthd=0x{:x} ipehr=0x{:08x} eir=0x{:x} esr=0x{:x} mi_mode=0x{:x} csb_w={} seqno={} (oczekiwano {})",
            self.reg(RING_HEAD),
            self.reg(RING_TAIL),
            self.reg(RING_ACTHD),
            self.reg(RING_IPEHR),
            self.reg(RING_EIR),
            self.reg(RING_ESR),
            self.reg(RING_MI_MODE),
            self.hwsp32(HWS_CSB_WRITE),
            self.hwsp32(HWS_SEQNO),
            self.seqno
        )
    }

    /// Copies a w x h rectangle of 32-bit pixels between two linear
    /// surfaces mapped in the PPGTT. Pitches in bytes, 64-byte aligned.
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &mut self,
        src: u64,
        src_pitch: u32,
        sx: u32,
        sy: u32,
        dst: u64,
        dst_pitch: u32,
        dx: u32,
        dy: u32,
        w: u32,
        h: u32,
    ) -> Result<(), GtError> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        self.emit(&[
            XY_FAST_COPY_BLT,
            FAST_COPY_32BPP | (dst_pitch & 0xFFFF),
            dy << 16 | dx,
            (dy + h) << 16 | (dx + w),
            dst as u32,
            (dst >> 32) as u32,
            sy << 16 | sx,
            src_pitch & 0xFFFF,
            src as u32,
            (src >> 32) as u32,
        ]);
        self.submit_and_wait(500)
    }

    /// Copies two small DMA buffers and compares them. Run once at start-up
    /// before anything is put on screen through the GPU.
    pub fn self_test(&mut self) -> Result<(), GtError> {
        const W: usize = 64;
        let a = Dma::alloc(W * W * 4).ok_or(GtError::NoMemory)?;
        let b = Dma::alloc(W * W * 4).ok_or(GtError::NoMemory)?;
        let pa = unsafe { core::slice::from_raw_parts_mut(a.virt as *mut u32, W * W) };
        for (i, p) in pa.iter_mut().enumerate() {
            *p = (i as u32).wrapping_mul(0x9E37_79B9) | 1;
        }
        flush_range(a.virt, a.len);
        flush_range(b.virt, b.len);
        let (pa_phys, pb_phys) = (a.phys, b.phys);
        let va = self.ppgtt.map(a.len / 4096, Cache::WriteBack, &|i| pa_phys + i as u64 * 4096).ok_or(GtError::NoMemory)?;
        let vb = self.ppgtt.map(b.len / 4096, Cache::Uncached, &|i| pb_phys + i as u64 * 4096).ok_or(GtError::NoMemory)?;
        self.copy(va, (W * 4) as u32, 0, 0, vb, (W * 4) as u32, 0, 0, W as u32, W as u32)?;
        flush_range(b.virt, b.len);
        let pb = unsafe { core::slice::from_raw_parts(b.virt as *const u32, W * W) };
        let bad = pa.iter().zip(pb.iter()).filter(|(x, y)| x != y).count();
        if bad != 0 {
            return Err(GtError::Hang(alloc::format!("blit zakończony, ale {} z {} pikseli się nie zgadza; {}", bad, W * W, self.diagnose())));
        }
        Ok(())
    }
}
