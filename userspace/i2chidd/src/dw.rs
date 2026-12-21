//! Synopsys DesignWare I2C master, as found in Intel LPSS / Serial IO
//! controllers (PCI class 0C/80, BAR0: DesignWare core at 0, LPSS private
//! registers at 0x200) and AMD FCH / ACPI-mode controllers found through
//! ACPI. Polled, no interrupts, no DMA.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::fmt::Write;

use rt::hw::{Mmio, PciDev};
use rt::time;

use crate::say;

const IC_CON: usize = 0x00;
const IC_TAR: usize = 0x04;
const IC_DATA_CMD: usize = 0x10;
const IC_SS_SCL_HCNT: usize = 0x14;
const IC_SS_SCL_LCNT: usize = 0x18;
const IC_FS_SCL_HCNT: usize = 0x1C;
const IC_FS_SCL_LCNT: usize = 0x20;
const IC_INTR_MASK: usize = 0x30;
const IC_RAW_INTR_STAT: usize = 0x34;
const IC_RX_TL: usize = 0x38;
const IC_TX_TL: usize = 0x3C;
const IC_CLR_INTR: usize = 0x40;
const IC_CLR_TX_ABRT: usize = 0x54;
const IC_ENABLE: usize = 0x6C;
const IC_STATUS: usize = 0x70;
const IC_TXFLR: usize = 0x74;
const IC_RXFLR: usize = 0x78;
const IC_SDA_HOLD: usize = 0x7C;
const IC_TX_ABRT_SOURCE: usize = 0x80;
const IC_ENABLE_STATUS: usize = 0x9C;
const IC_COMP_PARAM_1: usize = 0xF4;
const IC_COMP_VERSION: usize = 0xF8;
const IC_COMP_TYPE: usize = 0xFC;

const LPSS_CLOCK_PARAMS: usize = 0x200;
const LPSS_RESETS: usize = 0x204;
const LPSS_CAPS: usize = 0x2FC;

const CON_MASTER: u32 = 1;
const CON_SPEED_STD: u32 = 1 << 1;
const CON_SPEED_FAST: u32 = 2 << 1;
const CON_RESTART_EN: u32 = 1 << 5;
const CON_SLAVE_DISABLE: u32 = 1 << 6;

const CMD_READ: u32 = 1 << 8;
const CMD_STOP: u32 = 1 << 9;
const CMD_RESTART: u32 = 1 << 10;
const INTR_TX_ABRT: u32 = 1 << 6;
const STATUS_MST_ACTIVITY: u32 = 1 << 5;

const DW_COMP_TYPE: u32 = 0x4457_0140;
const VERSION_WITH_SDA_HOLD: u32 = 0x3131_312A;

/// Input clock assumed until told otherwise: the fastest LPSS clock, so
/// that computed bus speeds are upper bounds.
pub const DEFAULT_CLOCK_MHZ: u32 = 216;
const SDA_HOLD_NS: u32 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I2cError {
    /// Address or data not acknowledged: nothing at that address.
    Nack,
    Timeout,
    Abort(u32),
}

impl I2cError {
    pub fn describe(self) -> String {
        match self {
            I2cError::Nack => "NACK".into(),
            I2cError::Timeout => "timeout".into(),
            I2cError::Abort(src) => alloc::format!("abort {src:#x}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// Whatever counts the firmware (or the reset defaults) left.
    Firmware,
    Khz(u32),
}

#[derive(Default)]
pub struct Stats {
    pub ok: Cell<u32>,
    pub nack: Cell<u32>,
    pub timeout: Cell<u32>,
    pub abort: Cell<u32>,
    pub last_abort: Cell<u32>,
}

fn bump(c: &Cell<u32>) {
    c.set(c.get().wrapping_add(1));
}

pub struct Controller {
    regs: Mmio,
    ids: String,
    lpss: bool,
    tx_depth: usize,
    rx_depth: usize,
    firmware_counts: (u32, u32),
    pub clock_mhz: u32,
    pub speed: Speed,
    pub stats: Stats,
    pub name: String,
}

fn is_lpss_i2c(d: &PciDev) -> bool {
    d.vendor == 0x8086 && d.class == 0x0C && d.subclass == 0x80
}

/// Intel serial IO functions as the firmware left them, also those that
/// turn out not to be I2C, for the `buses` debug listing.
pub fn describe_pci() -> String {
    let mut out = String::new();
    for dev in rt::hw::pci_devices().iter().filter(|d| is_lpss_i2c(d)) {
        let pm = pm_state(dev).map_or(String::from("?"), |s| alloc::format!("D{s}"));
        let cmd = dev.read(4).unwrap_or(0) & 0xFFFF;
        let _ = writeln!(
            out,
            "{} {:04x}:{:04x} bar0={:#x} ({} B) cmd={cmd:#06x} {pm}",
            dev.location(),
            dev.vendor,
            dev.device,
            dev.bar[0],
            dev.bar_size[0]
        );
    }
    if out.is_empty() {
        out.push_str("brak funkcji PCI klasy 0c/80 od Intela (kontrolery I2C ukryte lub w trybie ACPI?)\n");
    }
    for dev in rt::hw::pci_devices().iter().filter(|d| d.class == 0x09) {
        let _ = writeln!(
            out,
            "{} {:04x}:{:04x} klasa 09/{:02x}: kontroler wejścia (np. Intel THC), nieobsługiwany",
            dev.location(),
            dev.vendor,
            dev.device,
            dev.subclass
        );
    }
    out
}

pub fn lspci() -> String {
    let mut out = String::new();
    for d in rt::hw::pci_devices() {
        let _ = writeln!(
            out,
            "{} {:04x}:{:04x} {:02x}/{:02x}/{:02x} bar0={:#x}",
            d.location(),
            d.vendor,
            d.device,
            d.class,
            d.subclass,
            d.prog_if,
            d.bar[0]
        );
    }
    out
}

/// Every Intel LPSS function that turns out to be a DesignWare I2C core.
/// LPSS UARTs and SPI controllers share the class code; the component type
/// register tells them apart.
pub fn find_all() -> Vec<Controller> {
    let mut out = Vec::new();
    for dev in rt::hw::pci_devices().into_iter().filter(is_lpss_i2c) {
        if dev.is_io(0) || dev.bar[0] == 0 {
            say!("{} {:04x}:{:04x}: brak BAR0 (kontroler w trybie ACPI?)", dev.location(), dev.vendor, dev.device);
            continue;
        }
        power_up(&dev);
        restore_bar0(&dev);
        dev.enable(true, false, true);
        let Some(regs) = dev.map(0) else {
            say!("{}: nie udało się zmapować BAR0", dev.location());
            continue;
        };
        if regs.len < 0x300 {
            say!("{}: BAR0 za mały ({} B)", dev.location(), regs.len);
            continue;
        }
        let resets = regs.read32(LPSS_RESETS);
        if resets & 0x7 != 0x7 {
            regs.write32(LPSS_RESETS, 0x7);
            time::sleep_ms(1);
        }
        let comp_type = regs.read32(IC_COMP_TYPE);
        if comp_type != DW_COMP_TYPE {
            say!("{} {:04x}:{:04x}: nie I2C (typ rdzenia {:08x}, resets {:x})", dev.location(), dev.vendor, dev.device, comp_type, resets);
            continue;
        }
        let ids = alloc::format!("{:04x}:{:04x}", dev.vendor, dev.device);
        out.push(Controller::attach(regs, dev.location(), ids, true, DEFAULT_CLOCK_MHZ));
    }
    for a in crate::acpi::dw_controllers() {
        let Some(regs) = rt::hw::map_phys(a.base & !0xFFF, 0x1000) else {
            say!("{} @ {:#x}: jądro nie pozwoliło zmapować", a.id, a.base);
            continue;
        };
        let comp_type = regs.read32(IC_COMP_TYPE);
        if comp_type != DW_COMP_TYPE {
            say!("{} @ {:#x}: nie DesignWare (typ {:08x})", a.id, a.base, comp_type);
            continue;
        }
        let amd = a.id.starts_with("AMD");
        let name = alloc::format!("{}@{:x}", a.id, a.base);
        // AMD FCH feeds the core 150 MHz, Intel LPSS in ACPI mode 100 MHz
        out.push(Controller::attach(regs, name, a.id.clone(), !amd, if amd { 150 } else { 100 }));
    }
    out
}

impl Controller {
    fn attach(regs: Mmio, name: String, ids: String, lpss: bool, clock_mhz: u32) -> Controller {
        let param = regs.read32(IC_COMP_PARAM_1);
        let tx_depth = (((param >> 16) & 0xFF) as usize + 1).clamp(2, 256);
        let rx_depth = (((param >> 8) & 0xFF) as usize + 1).clamp(2, 256);
        let firmware_counts = (regs.read32(IC_SS_SCL_HCNT), regs.read32(IC_SS_SCL_LCNT));
        say!("{name} {ids}: DesignWare I2C, FIFO tx {tx_depth} rx {rx_depth}, SS hcnt/lcnt {}/{}", firmware_counts.0, firmware_counts.1);
        let mut c = Controller {
            regs,
            ids,
            lpss,
            tx_depth,
            rx_depth,
            firmware_counts,
            clock_mhz,
            speed: Speed::Firmware,
            stats: Stats::default(),
            name,
        };
        c.init();
        c
    }
}

fn pm_state(dev: &PciDev) -> Option<u32> {
    let (ptr, _) = dev.capabilities().into_iter().find(|c| c.1 == 0x01)?;
    dev.read(ptr + 4).map(|v| v & 3)
}

/// Leaving D3hot may reset the function, BARs included; put back the
/// address the kernel placed BAR0 (64-bit) at.
fn restore_bar0(dev: &PciDev) {
    let lo = dev.read(0x10).unwrap_or(0);
    let hi = dev.read(0x14).unwrap_or(0);
    let current = (hi as u64) << 32 | (lo & !0xF) as u64;
    if current != dev.bar[0] {
        say!("{}: BAR0 {:#x} zamiast {:#x}, przywracam", dev.location(), current, dev.bar[0]);
        dev.write(0x10, (dev.bar[0] as u32 & !0xF) | (lo & 0xF));
        dev.write(0x14, (dev.bar[0] >> 32) as u32);
    }
}

/// PCI power management: firmware often leaves unused LPSS functions in D3.
fn power_up(dev: &PciDev) {
    for (ptr, id) in dev.capabilities() {
        if id != 0x01 {
            continue;
        }
        let off = ptr + 4;
        if let Some(pmcsr) = dev.read(off) {
            if pmcsr & 3 != 0 {
                say!("{}: wybudzanie z D{}", dev.location(), pmcsr & 3);
                dev.write(off, pmcsr & !3);
                time::sleep_ms(10);
            }
        }
    }
}

impl Controller {
    fn disable(&self) {
        self.regs.write32(IC_ENABLE, 0);
        for _ in 0..100 {
            if self.regs.read32(IC_ENABLE_STATUS) & 1 == 0 {
                return;
            }
            time::sleep_ns(100_000);
        }
    }

    fn init(&mut self) {
        self.disable();
        self.apply_speed();
        if self.regs.read32(IC_COMP_VERSION) >= VERSION_WITH_SDA_HOLD {
            let hold = self.regs.read32(IC_SDA_HOLD);
            let wanted = self.clock_mhz * SDA_HOLD_NS / 1000;
            if hold & 0xFFFF < wanted {
                self.regs.write32(IC_SDA_HOLD, (hold & !0xFFFF) | wanted);
            }
        }
        self.regs.write32(IC_RX_TL, 0);
        self.regs.write32(IC_TX_TL, 0);
        self.regs.write32(IC_INTR_MASK, 0);
        let _ = self.regs.read32(IC_CLR_INTR);
    }

    /// High and low SCL periods in input clock cycles for `khz`, with the
    /// 40/60 split and margins the I2C timing spec asks for.
    fn counts_for(&self, khz: u32) -> (u32, u32) {
        let period = self.clock_mhz * 1000 / khz.max(1);
        let high = (period * 2 / 5).max(8);
        let low = period.saturating_sub(high).max(8);
        (high, low)
    }

    fn apply_speed(&self) {
        let base = CON_MASTER | CON_RESTART_EN | CON_SLAVE_DISABLE;
        match self.speed {
            Speed::Firmware => {
                self.regs.write32(IC_SS_SCL_HCNT, self.firmware_counts.0.max(8));
                self.regs.write32(IC_SS_SCL_LCNT, self.firmware_counts.1.max(8));
                self.regs.write32(IC_CON, base | CON_SPEED_STD);
            }
            Speed::Khz(khz) if khz <= 100 => {
                let (h, l) = self.counts_for(khz);
                self.regs.write32(IC_SS_SCL_HCNT, h);
                self.regs.write32(IC_SS_SCL_LCNT, l);
                self.regs.write32(IC_CON, base | CON_SPEED_STD);
            }
            Speed::Khz(khz) => {
                let (h, l) = self.counts_for(khz.min(1000));
                self.regs.write32(IC_FS_SCL_HCNT, h);
                self.regs.write32(IC_FS_SCL_LCNT, l);
                self.regs.write32(IC_CON, base | CON_SPEED_FAST);
            }
        }
    }

    pub fn set_speed(&mut self, speed: Speed, clock_mhz: Option<u32>) {
        if let Some(c) = clock_mhz {
            self.clock_mhz = c.clamp(10, 1000);
        }
        self.speed = speed;
        self.init();
    }

    /// Approximate SCL frequency for the current counts and assumed clock.
    pub fn bus_khz(&self) -> u32 {
        let fast = self.regs.read32(IC_CON) & (3 << 1) == CON_SPEED_FAST;
        let (h, l) = if fast {
            (self.regs.read32(IC_FS_SCL_HCNT), self.regs.read32(IC_FS_SCL_LCNT))
        } else {
            (self.regs.read32(IC_SS_SCL_HCNT), self.regs.read32(IC_SS_SCL_LCNT))
        };
        self.clock_mhz * 1000 / (h + l).max(1)
    }

    pub fn describe(&self) -> String {
        let r = |off| self.regs.read32(off);
        let s = &self.stats;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "{} {} fifo {}/{} ~{} kHz (zegar {} MHz, {:?})",
            self.name,
            self.ids,
            self.tx_depth,
            self.rx_depth,
            self.bus_khz(),
            self.clock_mhz,
            self.speed
        );
        let _ = writeln!(
            out,
            "  con={:#x} ss={}/{} fs={}/{} hold={:#x} status={:#x} raw_intr={:#x} ver={:#x}",
            r(IC_CON),
            r(IC_SS_SCL_HCNT),
            r(IC_SS_SCL_LCNT),
            r(IC_FS_SCL_HCNT),
            r(IC_FS_SCL_LCNT),
            r(IC_SDA_HOLD),
            r(IC_STATUS),
            r(IC_RAW_INTR_STAT),
            r(IC_COMP_VERSION)
        );
        let _ = writeln!(
            out,
            "  lpss clk={:#x} resets={:#x} caps={:#x}  transfery ok={} nack={} timeout={} abort={} (ostatni {:#x})",
            if self.lpss { r(LPSS_CLOCK_PARAMS) } else { 0 },
            if self.lpss { r(LPSS_RESETS) } else { 0 },
            if self.lpss { r(LPSS_CAPS) } else { 0 },
            s.ok.get(),
            s.nack.get(),
            s.timeout.get(),
            s.abort.get(),
            s.last_abort.get()
        );
        out
    }

    /// Addresses that acknowledge a one byte read, like i2cdetect -r.
    pub fn scan(&self) -> Vec<u16> {
        (0x08..0x78u16).filter(|&a| self.transfer(a, &[], 1).is_ok()).collect()
    }

    fn fail(&self, e: I2cError) -> Result<Vec<u8>, I2cError> {
        match e {
            I2cError::Nack => bump(&self.stats.nack),
            I2cError::Timeout => bump(&self.stats.timeout),
            I2cError::Abort(src) => {
                bump(&self.stats.abort);
                self.stats.last_abort.set(src);
            }
        }
        Err(e)
    }

    fn abort_source(&self) -> I2cError {
        let src = self.regs.read32(IC_TX_ABRT_SOURCE);
        let _ = self.regs.read32(IC_CLR_TX_ABRT);
        self.disable();
        // bits 0..3: 7/10-bit address or data NACK
        if src & 0xF != 0 { I2cError::Nack } else { I2cError::Abort(src) }
    }

    /// Writes `wr` (may be empty), then reads `rd_len` bytes after a
    /// repeated start, all in one transaction to 7-bit address `addr`.
    pub fn transfer(&self, addr: u16, wr: &[u8], rd_len: usize) -> Result<Vec<u8>, I2cError> {
        self.disable();
        self.regs.write32(IC_TAR, addr as u32 & 0x7F);
        let _ = self.regs.read32(IC_CLR_INTR);
        self.regs.write32(IC_ENABLE, 1);

        let total = wr.len() + rd_len;
        let mut cmds = 0usize;
        let mut out = Vec::with_capacity(rd_len);
        let bus_ms = (total as u64 * 9_000) / (self.bus_khz().max(10) as u64 * 1000);
        let deadline = time::now_ms() + 50 + bus_ms * 2;
        while out.len() < rd_len || cmds < total {
            if self.regs.read32(IC_RAW_INTR_STAT) & INTR_TX_ABRT != 0 {
                let e = self.abort_source();
                return self.fail(e);
            }
            while cmds < total && (self.regs.read32(IC_TXFLR) as usize) < self.tx_depth {
                // never run more reads ahead than the RX FIFO can hold
                if cmds >= wr.len() && cmds - wr.len() >= out.len() + self.rx_depth {
                    break;
                }
                let mut v = if cmds < wr.len() { wr[cmds] as u32 } else { CMD_READ };
                if cmds == wr.len() && !wr.is_empty() {
                    v |= CMD_RESTART;
                }
                if cmds + 1 == total {
                    v |= CMD_STOP;
                }
                self.regs.write32(IC_DATA_CMD, v);
                cmds += 1;
            }
            while (self.regs.read32(IC_RXFLR) as usize) > 0 && out.len() < rd_len {
                out.push(self.regs.read32(IC_DATA_CMD) as u8);
            }
            if time::now_ms() > deadline {
                self.disable();
                return self.fail(I2cError::Timeout);
            }
        }
        // let the STOP go out
        for _ in 0..200 {
            if self.regs.read32(IC_STATUS) & STATUS_MST_ACTIVITY == 0 {
                break;
            }
            time::sleep_ns(20_000);
        }
        if self.regs.read32(IC_RAW_INTR_STAT) & INTR_TX_ABRT != 0 {
            let e = self.abort_source();
            return self.fail(e);
        }
        bump(&self.stats.ok);
        Ok(out)
    }

    pub fn write(&self, addr: u16, data: &[u8]) -> Result<(), I2cError> {
        self.transfer(addr, data, 0).map(|_| ())
    }
}
