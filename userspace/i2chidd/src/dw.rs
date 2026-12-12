//! Synopsys DesignWare I2C master, as found in Intel LPSS / Serial IO
//! controllers (PCI class 0C/80, BAR0: DesignWare core at 0, LPSS private
//! registers at 0x200). Polled, no interrupts, no DMA.

use alloc::vec::Vec;

use rt::hw::{Mmio, PciDev};
use rt::println;
use rt::time;

const IC_CON: usize = 0x00;
const IC_TAR: usize = 0x04;
const IC_DATA_CMD: usize = 0x10;
const IC_SS_SCL_HCNT: usize = 0x14;
const IC_SS_SCL_LCNT: usize = 0x18;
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
const IC_TX_ABRT_SOURCE: usize = 0x80;
const IC_ENABLE_STATUS: usize = 0x9C;
const IC_COMP_PARAM_1: usize = 0xF4;
const IC_COMP_TYPE: usize = 0xFC;

const LPSS_RESETS: usize = 0x204;

const CMD_READ: u32 = 1 << 8;
const CMD_STOP: u32 = 1 << 9;
const CMD_RESTART: u32 = 1 << 10;
const INTR_TX_ABRT: u32 = 1 << 6;
const STATUS_MST_ACTIVITY: u32 = 1 << 5;

const DW_COMP_TYPE: u32 = 0x4457_0140;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I2cError {
    /// Address or data not acknowledged: nothing at that address.
    Nack,
    Timeout,
    Abort(u32),
}

pub struct Controller {
    regs: Mmio,
    tx_depth: usize,
    pub name: alloc::string::String,
}

fn is_lpss_i2c(d: &PciDev) -> bool {
    d.vendor == 0x8086 && d.class == 0x0C && d.subclass == 0x80
}

/// Every Intel LPSS function that turns out to be a DesignWare I2C core.
/// LPSS UARTs and SPI controllers share the class code; the component type
/// register tells them apart.
pub fn find_all() -> Vec<Controller> {
    let mut out = Vec::new();
    for dev in rt::hw::pci_devices().iter().filter(|d| is_lpss_i2c(d)) {
        if dev.is_io(0) || dev.bar[0] == 0 {
            println!("[i2chidd] {} {:04x}:{:04x}: brak BAR0 (kontroler w trybie ACPI?)", dev.location(), dev.vendor, dev.device);
            continue;
        }
        power_up(dev);
        dev.enable(true, false, true);
        let Some(regs) = dev.map(0) else { continue };
        if regs.len < 0x300 {
            continue;
        }
        // Take the function out of reset (LPSS private register block).
        regs.write32(LPSS_RESETS, 0x7);
        time::sleep_ms(1);
        let comp_type = regs.read32(IC_COMP_TYPE);
        if comp_type != DW_COMP_TYPE {
            println!("[i2chidd] {} {:04x}:{:04x}: nie I2C (typ rdzenia {:08x})", dev.location(), dev.vendor, dev.device, comp_type);
            continue;
        }
        let param = regs.read32(IC_COMP_PARAM_1);
        let tx_depth = (((param >> 16) & 0xFF) as usize + 1).clamp(2, 256);
        println!("[i2chidd] {} {:04x}:{:04x}: DesignWare I2C, FIFO {}", dev.location(), dev.vendor, dev.device, tx_depth);
        let mut c = Controller { regs, tx_depth, name: dev.location() };
        c.init();
        out.push(c);
    }
    out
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
        // Standard mode (100 kHz). The LPSS input clock is 100 to 216 MHz
        // depending on the chipset; firmware normally programmed the counts
        // already, otherwise pick values that stay <= 100 kHz at 216 MHz.
        if self.regs.read32(IC_SS_SCL_HCNT) < 8 || self.regs.read32(IC_SS_SCL_LCNT) < 8 {
            self.regs.write32(IC_SS_SCL_HCNT, 1000);
            self.regs.write32(IC_SS_SCL_LCNT, 1200);
        }
        // master, standard speed, restart enabled, slave disabled
        self.regs.write32(IC_CON, 1 | (1 << 1) | (1 << 5) | (1 << 6));
        self.regs.write32(IC_RX_TL, 0);
        self.regs.write32(IC_TX_TL, 0);
        self.regs.write32(IC_INTR_MASK, 0);
        let _ = self.regs.read32(IC_CLR_INTR);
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
        let deadline = time::now_ms() + 50 + (total as u64) / 4;
        while out.len() < rd_len || cmds < total {
            let raw = self.regs.read32(IC_RAW_INTR_STAT);
            if raw & INTR_TX_ABRT != 0 {
                let src = self.regs.read32(IC_TX_ABRT_SOURCE);
                let _ = self.regs.read32(IC_CLR_TX_ABRT);
                self.disable();
                // bits 0..3: 7/10-bit address or data NACK
                return Err(if src & 0xF != 0 { I2cError::Nack } else { I2cError::Abort(src) });
            }
            while cmds < total && (self.regs.read32(IC_TXFLR) as usize) < self.tx_depth {
                let last = cmds + 1 == total;
                let mut v = if cmds < wr.len() { wr[cmds] as u32 } else { CMD_READ };
                if cmds == wr.len() && !wr.is_empty() {
                    v |= CMD_RESTART;
                }
                if last {
                    v |= CMD_STOP;
                }
                // never run more reads ahead than the RX FIFO can hold
                if cmds >= wr.len() && cmds - wr.len() >= out.len() + self.tx_depth {
                    break;
                }
                self.regs.write32(IC_DATA_CMD, v);
                cmds += 1;
            }
            while (self.regs.read32(IC_RXFLR) as usize) > 0 && out.len() < rd_len {
                out.push(self.regs.read32(IC_DATA_CMD) as u8);
            }
            if time::now_ms() > deadline {
                self.disable();
                return Err(I2cError::Timeout);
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
            let _ = self.regs.read32(IC_CLR_TX_ABRT);
            self.disable();
            return Err(I2cError::Nack);
        }
        Ok(out)
    }

    pub fn write(&self, addr: u16, data: &[u8]) -> Result<(), I2cError> {
        self.transfer(addr, data, 0).map(|_| ())
    }
}
