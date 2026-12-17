//! Intel 8254x / 82574 / I217 / I218 / I219 (e1000, e1000e) with legacy
//! descriptors. One driver covers QEMU's e1000/e1000e and the
//! "Intel Ethernet Connection I219" found in most Intel laptops.
//! PCH parts (82577 and newer) get the e1000e bring-up quirks: PHY wake-up
//! from ULP, LANPHYPC power cycle, the SPT+ transmit workarounds and ring
//! flush, and the MAC address read from the NVM in the platform SPI flash.

use rt::hw::{Dma, Mmio, PciDev};
use rt::time;

use crate::nic::Driver;

#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum Family {
    /// 8254x, plain e1000
    Classic,
    /// 82571..82583, standalone e1000e
    Pcie,
    /// 82577..82579, MAC in the chipset with an external PHY
    Pch,
    /// I217, I218 (Lynx Point): PHY with ultra low power mode
    Lpt,
    /// I219 from Sunrise Point (Skylake) onwards
    Spt,
}

pub const IDS: &[(u16, &str, Family)] = &[
    (0x100E, "82540EM", Family::Classic),
    (0x100F, "82545EM", Family::Classic),
    (0x1004, "82543GC", Family::Classic),
    (0x100C, "82544GC", Family::Classic),
    (0x1015, "82540EM", Family::Classic),
    (0x1026, "82545GM", Family::Classic),
    (0x1076, "82541GI", Family::Classic),
    (0x107C, "82541PI", Family::Classic),
    (0x105E, "82571EB", Family::Pcie),
    (0x107D, "82572EI", Family::Pcie),
    (0x108B, "82573V", Family::Pcie),
    (0x108C, "82573E", Family::Pcie),
    (0x109A, "82573L", Family::Pcie),
    (0x10D3, "82574L", Family::Pcie),
    (0x10F6, "82574LA", Family::Pcie),
    (0x150C, "82583V", Family::Pcie),
    (0x10EA, "82577LM", Family::Pch),
    (0x10EB, "82577LC", Family::Pch),
    (0x10EF, "82578DM", Family::Pch),
    (0x10F0, "82578DC", Family::Pch),
    (0x1502, "82579LM", Family::Pch),
    (0x1503, "82579V", Family::Pch),
    (0x153A, "I217-LM", Family::Lpt),
    (0x153B, "I217-V", Family::Lpt),
    (0x155A, "I218-LM", Family::Lpt),
    (0x1559, "I218-V", Family::Lpt),
    (0x15A0, "I218-LM", Family::Lpt),
    (0x15A1, "I218-V", Family::Lpt),
    (0x15A2, "I218-LM", Family::Lpt),
    (0x15A3, "I218-V", Family::Lpt),
    (0x156F, "I219-LM", Family::Spt),
    (0x1570, "I219-V", Family::Spt),
    (0x15B7, "I219-LM", Family::Spt),
    (0x15B8, "I219-V", Family::Spt),
    (0x15B9, "I219-LM", Family::Spt),
    (0x15D7, "I219-LM", Family::Spt),
    (0x15D8, "I219-V", Family::Spt),
    (0x15E3, "I219-LM", Family::Spt),
    (0x15D6, "I219-V", Family::Spt),
    (0x15BB, "I219-LM", Family::Spt),
    (0x15BC, "I219-V", Family::Spt),
    (0x15BD, "I219-LM", Family::Spt),
    (0x15BE, "I219-V", Family::Spt),
    (0x15BF, "I219-LM", Family::Spt),
    (0x15C0, "I219-V", Family::Spt),
    (0x15DF, "I219-LM", Family::Spt),
    (0x15E0, "I219-V", Family::Spt),
    (0x15E1, "I219-LM", Family::Spt),
    (0x15E2, "I219-V", Family::Spt),
    (0x0D4E, "I219-LM", Family::Spt),
    (0x0D4F, "I219-V", Family::Spt),
    (0x0D4C, "I219-LM", Family::Spt),
    (0x0D4D, "I219-V", Family::Spt),
    (0x0D53, "I219-LM", Family::Spt),
    (0x0D55, "I219-V", Family::Spt),
    (0x15FB, "I219-LM", Family::Spt),
    (0x15FC, "I219-V", Family::Spt),
    (0x15F9, "I219-LM", Family::Spt),
    (0x15FA, "I219-V", Family::Spt),
    (0x15F4, "I219-LM", Family::Spt),
    (0x15F5, "I219-V", Family::Spt),
    (0x1A1E, "I219-LM", Family::Spt),
    (0x1A1F, "I219-V", Family::Spt),
    (0x1A1C, "I219-LM", Family::Spt),
    (0x1A1D, "I219-V", Family::Spt),
    (0x0DC7, "I219-LM", Family::Spt),
    (0x0DC8, "I219-V", Family::Spt),
    (0x0DC5, "I219-LM", Family::Spt),
    (0x0DC6, "I219-V", Family::Spt),
    (0x550A, "I219-LM", Family::Spt),
    (0x550B, "I219-V", Family::Spt),
    (0x550C, "I219-LM", Family::Spt),
    (0x550D, "I219-V", Family::Spt),
    (0x550E, "I219-LM", Family::Spt),
    (0x550F, "I219-V", Family::Spt),
    (0x5510, "I219-LM", Family::Spt),
    (0x5511, "I219-V", Family::Spt),
    (0x57A0, "I219-LM", Family::Spt),
    (0x57A1, "I219-V", Family::Spt),
    (0x57B3, "I219-LM", Family::Spt),
    (0x57B4, "I219-V", Family::Spt),
    (0x57B5, "I219-LM", Family::Spt),
    (0x57B6, "I219-V", Family::Spt),
    (0x57B7, "I219-LM", Family::Spt),
    (0x57B8, "I219-V", Family::Spt),
];

pub fn lookup(device: u16) -> Option<(&'static str, Family)> {
    IDS.iter().find(|e| e.0 == device).map(|e| (e.1, e.2))
}

const CTRL: usize = 0x0000;
const STATUS: usize = 0x0008;
const STRAP: usize = 0x000C;
const EERD: usize = 0x0014;
const CTRL_EXT: usize = 0x0018;
const MDIC: usize = 0x0020;
const FEXTNVM3: usize = 0x003C;
const FEXTNVM7: usize = 0x00E4;
const EXTCNF_CTRL: usize = 0x0F00;
const IOSFPC: usize = 0x0F28;
const TARC0: usize = 0x3840;
const H2ME: usize = 0x5B50;
const FWSM: usize = 0x5B54;
const FEXTNVM11: usize = 0x5BBC;
const ICR: usize = 0x00C0;
const IMC: usize = 0x00D8;
const IMS: usize = 0x00D0;
const ITR: usize = 0x00C4;
/// Link change, receive minimum threshold, receive overrun, receive timer.
const RX_INTERRUPTS: u32 = (1 << 2) | (1 << 4) | (1 << 6) | (1 << 7);
/// At most one interrupt every 50 µs (units of 256 ns).
const THROTTLE: u32 = 200;
const RCTL: usize = 0x0100;
const TCTL: usize = 0x0400;
const TIPG: usize = 0x0410;
const RDBAL: usize = 0x2800;
const RDBAH: usize = 0x2804;
const RDLEN: usize = 0x2808;
const RDH: usize = 0x2810;
const RDT: usize = 0x2818;
const RXDCTL: usize = 0x2828;
const TDBAL: usize = 0x3800;
const TDBAH: usize = 0x3804;
const TDLEN: usize = 0x3808;
const TDH: usize = 0x3810;
const TDT: usize = 0x3818;
const TXDCTL: usize = 0x3828;
const MTA: usize = 0x5200;
const RAL0: usize = 0x5400;
const RAH0: usize = 0x5404;

const CTRL_ASDE: u32 = 1 << 5;
const CTRL_SLU: u32 = 1 << 6;
const CTRL_RST: u32 = 1 << 26;
const CTRL_PHY_RST: u32 = 1 << 31;
const CTRL_LRST: u32 = 1 << 3;
const CTRL_LANPHYPC_OVERRIDE: u32 = 1 << 16;
const CTRL_LANPHYPC_VALUE: u32 = 1 << 17;
const CTRL_EXT_LPCD: u32 = 1 << 2;
const CTRL_EXT_FORCE_SMBUS: u32 = 1 << 11;
const CTRL_EXT_DRV_LOAD: u32 = 1 << 28;
const STATUS_LAN_INIT_DONE: u32 = 1 << 9;
const EXTCNF_SWFLAG: u32 = 1 << 5;
const FWSM_FW_VALID: u32 = 1 << 15;
const FWSM_ULP_CFG_DONE: u32 = 1 << 10;
const FWSM_RSPCIPHY: u32 = 1 << 6;
const H2ME_ULP: u32 = 1 << 11;
const H2ME_ENFORCE: u32 = 1 << 12;

const fn phy_reg(page: u32, reg: u32) -> u32 {
    (page << 5) | reg
}
const PHY_CTRL: u32 = 0;
const CV_SMB_CTRL: u32 = phy_reg(769, 23);
const HV_PM_CTRL: u32 = phy_reg(770, 17);
const ULP_CONFIG1: u32 = phy_reg(779, 16);

const RCTL_EN: u32 = 1 << 1;
const RCTL_BAM: u32 = 1 << 15;
const RCTL_SECRC: u32 = 1 << 26;
const TCTL_EN: u32 = 1 << 1;
const TCTL_PSP: u32 = 1 << 3;

const NRX: usize = 256;
const NTX: usize = 64;
const BUF: usize = 2048;

const DESC_DD: u32 = 1;

pub struct E1000 {
    mmio: Mmio,
    rx: Dma,
    tx: Dma,
    rx_bufs: Dma,
    tx_bufs: Dma,
    rx_cur: usize,
    tx_cur: usize,
    mac: [u8; 6],
    rx_packets: u64,
    tx_packets: u64,
}

fn read_eeprom(mmio: &Mmio, word: u32, modern: bool) -> Option<u16> {
    let (start, shift, done) = if modern { (1u32, 2u32, 1u32 << 1) } else { (1, 8, 1 << 4) };
    mmio.write32(EERD, start | (word << shift));
    for _ in 0..10_000 {
        let v = mmio.read32(EERD);
        if v & done != 0 {
            return Some((v >> 16) as u16);
        }
    }
    None
}

fn receive_address(mmio: &Mmio) -> Option<[u8; 6]> {
    let high = mmio.read32(RAH0);
    let low = mmio.read32(RAL0);
    let mac = [low as u8, (low >> 8) as u8, (low >> 16) as u8, (low >> 24) as u8, high as u8, (high >> 8) as u8];
    (high & (1 << 31) != 0 && mac != [0; 6] && mac != [0xFF; 6]).then_some(mac)
}

/// PCI config word that reports a descriptor ring the hardware still wants
/// to fetch from (I219); resetting in that state can hang the MAC.
const DESC_RING_STATUS: u8 = 0xE4;
const FLUSH_DESC_REQUIRED: u32 = 1 << 8;

const FLASH_SPT: usize = 0xE000;
const HSFSTS: usize = 0x04;
const HSFCTL: usize = 0x06;
const FADDR: usize = 0x08;
const FDATA0: usize = 0x10;
const HSFSTS_DONE: u16 = 1 << 0;
const HSFSTS_ERR: u16 = 1 << 1;
const HSFSTS_DAEL: u16 = 1 << 2;
const HSFSTS_BUSY: u16 = 1 << 5;
const HSFSTS_VALID: u16 = 1 << 14;
const HSFCTL_GO: u16 = 1 << 0;
const NVM_SIG_WORD: u32 = 0x13;

/// The NVM of a PCH part: two banks in the platform SPI flash, reached
/// through the flash registers (BAR1 up to Lynx Point, BAR0 + 0xE000 from
/// Sunrise Point, where they only take 32-bit accesses).
struct Flash<'a> {
    regs: &'a Mmio,
    at: usize,
    base: u32,
    bank_words: u32,
    spt: bool,
}

impl Flash<'_> {
    fn status(&self) -> u16 {
        if self.spt { self.regs.read32(self.at + HSFSTS) as u16 } else { self.regs.read16(self.at + HSFSTS) }
    }

    fn set_status(&self, v: u16) {
        if self.spt { self.regs.write32(self.at + HSFSTS, v as u32) } else { self.regs.write16(self.at + HSFSTS, v) }
    }

    fn set_control(&self, v: u16) {
        if self.spt { self.regs.write32(self.at + HSFSTS, (v as u32) << 16) } else { self.regs.write16(self.at + HSFCTL, v) }
    }

    /// Clears the previous cycle's flags; false when no cycle can start.
    fn idle(&self) -> bool {
        let status = self.status();
        if status & HSFSTS_VALID == 0 {
            return false;
        }
        self.set_status(status | HSFSTS_ERR | HSFSTS_DAEL);
        if !wait(|| self.status() & HSFSTS_BUSY == 0, 10) {
            return false;
        }
        self.set_status(HSFSTS_DONE);
        true
    }

    fn read(&self, byte: u32, len: u32) -> Option<u32> {
        for _ in 0..3 {
            if !self.idle() {
                return None;
            }
            let control = ((len - 1) << 8) as u16;
            self.set_control(control);
            self.regs.write32(self.at + FADDR, (self.base + byte) & 0x00FF_FFFF);
            self.set_control(control | HSFCTL_GO);
            if wait(|| self.status() & HSFSTS_DONE != 0, 10) && self.status() & HSFSTS_ERR == 0 {
                return Some(self.regs.read32(self.at + FDATA0));
            }
        }
        None
    }

    fn word(&self, word: u32) -> Option<u16> {
        if self.spt {
            let dword = self.read((word & !1) * 2, 4)?;
            Some(if word & 1 == 0 { dword as u16 } else { (dword >> 16) as u16 })
        } else {
            self.read(word * 2, 2).map(|v| v as u16)
        }
    }

    fn mac(&self) -> Option<[u8; 6]> {
        let bank = (0..2).find(|b| self.word(b * self.bank_words + NVM_SIG_WORD).is_some_and(|w| (w >> 8) & 0xC0 == 0x80))?;
        let mut mac = [0u8; 6];
        for i in 0..3 {
            let w = self.word(bank * self.bank_words + i)?;
            mac[i as usize * 2..i as usize * 2 + 2].copy_from_slice(&w.to_le_bytes());
        }
        (mac != [0; 6] && mac != [0xFF; 6] && mac[0] & 1 == 0).then_some(mac)
    }
}

fn nvm_mac(dev: &PciDev, mmio: &Mmio, family: Family) -> Option<[u8; 6]> {
    if family == Family::Spt {
        let words = (((mmio.read32(STRAP) >> 1) & 0x1F) + 1) * 4096 / 4;
        return Flash { regs: mmio, at: FLASH_SPT, base: 0, bank_words: words, spt: true }.mac();
    }
    let regs = dev.map(1)?;
    let gfpreg = regs.read32(0);
    let (first, last) = (gfpreg & 0x1FFF, (gfpreg >> 16) & 0x1FFF);
    let words = ((last + 1).checked_sub(first)? << 12) / 4;
    Flash { regs: &regs, at: 0, base: first << 12, bank_words: words, spt: false }.mac()
}

/// A locally administered address for a card whose NVM could not be read.
fn random_mac() -> [u8; 6] {
    let r = time::now_ns().wrapping_mul(0x9E37_79B9_7F4A_7C15).to_le_bytes();
    [0x02, r[1], r[2], r[3], r[4], r[5]]
}

/// I219: if firmware left a transmit or receive ring the MAC still wants
/// to fetch from, feed it one descriptor before the reset (e1000e does the
/// same in e1000_flush_desc_rings).
fn flush_rings(dev: &PciDev, mmio: &Mmio) {
    mmio.write32(FEXTNVM11, mmio.read32(FEXTNVM11) | (1 << 13));
    let stuck = || dev.read(DESC_RING_STATUS).is_some_and(|v| v & FLUSH_DESC_REQUIRED != 0);
    if !stuck() || mmio.read32(TDLEN) == 0 {
        return;
    }
    let Some(ring) = Dma::alloc(4096) else { return };
    ring.write64(0, ring.phys + 2048);
    ring.write32(8, 512 | (0x02 << 24));
    ring.write32(12, 0);
    let tctl = mmio.read32(TCTL);
    mmio.write32(TCTL, tctl & !TCTL_EN);
    mmio.write32(TDBAL, ring.phys as u32);
    mmio.write32(TDBAH, (ring.phys >> 32) as u32);
    mmio.write32(TDLEN, 128);
    mmio.write32(TDH, 0);
    mmio.write32(TDT, 0);
    mmio.write32(TCTL, tctl | TCTL_EN);
    mmio.write32(TDT, 1);
    time::sleep_ms(1);
    if !stuck() {
        return;
    }
    let rctl = mmio.read32(RCTL);
    mmio.write32(RCTL, rctl & !RCTL_EN);
    mmio.read32(STATUS);
    time::sleep_ms(1);
    mmio.write32(RXDCTL, (mmio.read32(RXDCTL) & 0xFFFF_C000) | 0x1F | (1 << 8) | (1 << 24));
    mmio.write32(RCTL, rctl | RCTL_EN);
    mmio.read32(STATUS);
    time::sleep_ms(1);
    mmio.write32(RCTL, rctl & !RCTL_EN);
}

fn wait(mut done: impl FnMut() -> bool, ms: u32) -> bool {
    for _ in 0..ms {
        if done() {
            return true;
        }
        time::sleep_ms(1);
    }
    done()
}

/// MDIO access to the PHY of a PCH part. Callers hold the SWFLAG semaphore.
struct Phy<'a> {
    mmio: &'a Mmio,
}

impl<'a> Phy<'a> {
    fn acquire(mmio: &'a Mmio) -> Option<Phy<'a>> {
        let ok = wait(
            || {
                mmio.write32(EXTCNF_CTRL, mmio.read32(EXTCNF_CTRL) | EXTCNF_SWFLAG);
                mmio.read32(EXTCNF_CTRL) & EXTCNF_SWFLAG != 0
            },
            200,
        );
        ok.then_some(Phy { mmio })
    }

    fn mdic(&self, phy: u32, reg: u32, op: u32, data: u16) -> Option<u16> {
        self.mmio.write32(MDIC, data as u32 | (reg & 0x1F) << 16 | phy << 21 | op << 26);
        let mut v = 0;
        let ready = wait(
            || {
                v = self.mmio.read32(MDIC);
                v & (1 << 28) != 0
            },
            10,
        );
        (ready && v & (1 << 30) == 0).then_some(v as u16)
    }

    fn page(&self, reg: u32) -> u32 {
        let page = reg >> 5;
        let phy = if page >= 768 { 1 } else { 2 };
        if page > 0 {
            self.mdic(phy, 0x1F, 1, (page << 5) as u16);
        }
        phy
    }

    fn read(&self, reg: u32) -> Option<u16> {
        let phy = self.page(reg);
        self.mdic(phy, reg, 2, 0)
    }

    fn write(&self, reg: u32, value: u16) -> Option<()> {
        let phy = self.page(reg);
        self.mdic(phy, reg, 1, value).map(|_| ())
    }
}

impl Drop for Phy<'_> {
    fn drop(&mut self) {
        self.mmio.write32(EXTCNF_CTRL, self.mmio.read32(EXTCNF_CTRL) & !EXTCNF_SWFLAG);
    }
}

/// Power-cycle the PHY through the LANPHYPC pin, which also brings it out of
/// the ultra low power state firmware leaves it in on suspend or shutdown.
fn toggle_lanphypc(mmio: &Mmio) {
    mmio.write32(FEXTNVM3, (mmio.read32(FEXTNVM3) & !(3 << 26)) | (2 << 26));
    let ctrl = (mmio.read32(CTRL) | CTRL_LANPHYPC_OVERRIDE) & !CTRL_LANPHYPC_VALUE;
    mmio.write32(CTRL, ctrl);
    mmio.read32(STATUS);
    time::sleep_ms(1);
    mmio.write32(CTRL, ctrl & !CTRL_LANPHYPC_OVERRIDE);
    mmio.read32(STATUS);
    wait(|| mmio.read32(CTRL_EXT) & CTRL_EXT_LPCD != 0, 100);
    time::sleep_ms(30);
}

fn disable_ulp(mmio: &Mmio) {
    if mmio.read32(FWSM) & FWSM_FW_VALID != 0 {
        // the management engine owns the PHY: ask it to leave ULP
        mmio.write32(H2ME, (mmio.read32(H2ME) & !H2ME_ULP) | H2ME_ENFORCE);
        wait(|| mmio.read32(FWSM) & FWSM_ULP_CFG_DONE == 0, 300);
        mmio.write32(H2ME, mmio.read32(H2ME) & !H2ME_ENFORCE);
        return;
    }
    let Some(phy) = Phy::acquire(mmio) else { return };
    toggle_lanphypc(mmio);
    let smb = match phy.read(CV_SMB_CTRL) {
        Some(v) => Some(v),
        None => {
            mmio.write32(CTRL_EXT, mmio.read32(CTRL_EXT) | CTRL_EXT_FORCE_SMBUS);
            time::sleep_ms(50);
            phy.read(CV_SMB_CTRL)
        }
    };
    if let Some(v) = smb {
        phy.write(CV_SMB_CTRL, v & !1);
    }
    mmio.write32(CTRL_EXT, mmio.read32(CTRL_EXT) & !CTRL_EXT_FORCE_SMBUS);
    if let Some(v) = phy.read(HV_PM_CTRL) {
        phy.write(HV_PM_CTRL, v | 0x4000);
    }
    if let Some(v) = phy.read(ULP_CONFIG1) {
        // IND, STICKY_ULP, INBAND_EXIT, WOL_HOST, RESET_TO_SMBUS, EN_ULP_LANPHYPC,
        // DIS_CLR_STICKY_ON_PERST, DISABLE_SMB_PERST
        let v = v & !0x1D74;
        phy.write(ULP_CONFIG1, v);
        phy.write(ULP_CONFIG1, v | 1);
    }
    mmio.write32(FEXTNVM7, mmio.read32(FEXTNVM7) & !(1 << 5));
}

fn restart_autoneg(mmio: &Mmio) {
    let Some(phy) = Phy::acquire(mmio) else { return };
    if let Some(v) = phy.read(PHY_CTRL) {
        // auto-negotiation enable + restart, power down off
        phy.write(PHY_CTRL, (v | (1 << 12) | (1 << 9)) & !(1 << 11));
    }
}

fn reset(mmio: &Mmio, family: Family) {
    mmio.write32(IMC, 0xFFFF_FFFF);
    mmio.write32(RCTL, 0);
    mmio.write32(TCTL, TCTL_PSP);
    mmio.read32(STATUS);
    time::sleep_ms(10);
    let mut ctrl = mmio.read32(CTRL) | CTRL_RST;
    if family >= Family::Pch && mmio.read32(FWSM) & FWSM_RSPCIPHY != 0 {
        ctrl |= CTRL_PHY_RST;
    }
    let flag = if family >= Family::Pch { Phy::acquire(mmio) } else { None };
    mmio.write32(CTRL, ctrl);
    time::sleep_ms(20);
    wait(|| mmio.read32(CTRL) & CTRL_RST == 0, 1000);
    drop(flag);
    if family >= Family::Pch {
        wait(|| mmio.read32(STATUS) & STATUS_LAN_INIT_DONE != 0, 150);
        mmio.write32(STATUS, mmio.read32(STATUS) & !STATUS_LAN_INIT_DONE);
        time::sleep_ms(10);
    }
    mmio.write32(IMC, 0xFFFF_FFFF);
    mmio.read32(ICR);
}

impl E1000 {
    pub fn new(dev: &PciDev, family: Family) -> Option<E1000> {
        let modern = family != Family::Classic;
        dev.enable(true, false, true);
        let mmio = dev.map(0)?;
        let firmware_mac = receive_address(&mmio);
        if family == Family::Spt {
            flush_rings(dev, &mmio);
        }
        if family >= Family::Lpt {
            disable_ulp(&mmio);
        }
        reset(&mmio, family);
        let ctrl = mmio.read32(CTRL);
        mmio.write32(CTRL, (ctrl | CTRL_SLU | CTRL_ASDE) & !(CTRL_LRST | CTRL_PHY_RST));
        mmio.write32(CTRL_EXT, mmio.read32(CTRL_EXT) | CTRL_EXT_DRV_LOAD);
        if family >= Family::Pch {
            restart_autoneg(&mmio);
        }

        let mac = match receive_address(&mmio).or(firmware_mac) {
            Some(mac) => mac,
            None if family >= Family::Pch => nvm_mac(dev, &mmio, family).unwrap_or_else(|| {
                rt::println!("[netd] e1000: nie można odczytać MAC z NVM, używam losowego");
                random_mac()
            }),
            None => {
                let mut mac = [0u8; 6];
                for i in 0..3 {
                    let w = read_eeprom(&mmio, i, modern)?;
                    mac[i as usize * 2] = w as u8;
                    mac[i as usize * 2 + 1] = (w >> 8) as u8;
                }
                mac
            }
        };
        mmio.write32(RAL0, u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]));
        mmio.write32(RAH0, u16::from_le_bytes([mac[4], mac[5]]) as u32 | (1 << 31));
        for i in 0..128 {
            mmio.write32(MTA + i * 4, 0);
        }

        let rx = Dma::alloc(NRX * 16)?;
        let tx = Dma::alloc(NTX * 16)?;
        let rx_bufs = Dma::alloc(NRX * BUF)?;
        let tx_bufs = Dma::alloc(NTX * BUF)?;
        for i in 0..NRX {
            rx.write64(i * 16, rx_bufs.phys + (i * BUF) as u64);
            rx.write64(i * 16 + 8, 0);
        }
        for i in 0..NTX {
            tx.write64(i * 16, tx_bufs.phys + (i * BUF) as u64);
            tx.write32(i * 16 + 8, 0);
            tx.write32(i * 16 + 12, DESC_DD);
        }

        mmio.write32(RDBAL, rx.phys as u32);
        mmio.write32(RDBAH, (rx.phys >> 32) as u32);
        mmio.write32(RDLEN, (NRX * 16) as u32);
        mmio.write32(RDH, 0);
        mmio.write32(RDT, (NRX - 1) as u32);
        mmio.write32(TDBAL, tx.phys as u32);
        mmio.write32(TDBAH, (tx.phys >> 32) as u32);
        mmio.write32(TDLEN, (NTX * 16) as u32);
        mmio.write32(TDH, 0);
        mmio.write32(TDT, 0);
        if modern {
            // e1000e: descriptor write-back granularity and queue enable
            mmio.write32(RXDCTL, mmio.read32(RXDCTL) | (1 << 24) | (1 << 25));
            mmio.write32(TXDCTL, mmio.read32(TXDCTL) | (1 << 24) | (1 << 25));
        }
        if family == Family::Spt {
            // SPT+ transmit hang workarounds from e1000e
            mmio.write32(IOSFPC, mmio.read32(IOSFPC) | (1 << 16));
            mmio.write32(TARC0, mmio.read32(TARC0) | (3 << 28));
        }
        mmio.write32(RCTL, RCTL_EN | RCTL_BAM | RCTL_SECRC);
        let cold = if modern { 0x3F } else { 0x40 };
        mmio.write32(TCTL, TCTL_EN | TCTL_PSP | (0x0F << 4) | (cold << 12));
        mmio.write32(TIPG, 10 | (8 << 10) | (6 << 20));

        Some(E1000 { mmio, rx, tx, rx_bufs, tx_bufs, rx_cur: 0, tx_cur: 0, mac, rx_packets: 0, tx_packets: 0 })
    }
}

impl Driver for E1000 {
    fn mac(&self) -> [u8; 6] {
        self.mac
    }

    fn enable_interrupts(&mut self) -> bool {
        self.mmio.write32(ITR, THROTTLE);
        self.mmio.read32(ICR);
        self.mmio.write32(IMS, RX_INTERRUPTS);
        true
    }

    fn ack_interrupts(&mut self) {
        self.mmio.read32(ICR);
    }

    fn link(&self) -> (bool, u32, bool) {
        let st = self.mmio.read32(STATUS);
        let speed = match (st >> 6) & 3 {
            0 => 10,
            1 => 100,
            _ => 1000,
        };
        (st & (1 << 1) != 0, speed, st & 1 != 0)
    }

    fn send(&mut self, frame: &[u8]) -> bool {
        let i = self.tx_cur;
        if self.tx.read32(i * 16 + 12) & DESC_DD == 0 {
            return false;
        }
        let len = frame.len().clamp(60, BUF);
        let buf = &mut self.tx_bufs.as_mut_slice()[i * BUF..i * BUF + len];
        buf.fill(0);
        buf[..frame.len().min(len)].copy_from_slice(&frame[..frame.len().min(len)]);
        // length | CMD (EOP | IFCS | RS) << 24
        self.tx.write32(i * 16 + 8, len as u32 | (0x0B << 24));
        self.tx.write32(i * 16 + 12, 0);
        self.tx_cur = (i + 1) % NTX;
        self.mmio.write32(TDT, self.tx_cur as u32);
        self.tx_packets += 1;
        true
    }

    fn recv(&mut self, out: &mut [u8]) -> Option<usize> {
        let i = self.rx_cur;
        let status = self.rx.read32(i * 16 + 12);
        if status & DESC_DD == 0 {
            return None;
        }
        let len = (self.rx.read32(i * 16 + 8) & 0xFFFF) as usize;
        let errors = (status >> 8) & 0xFF;
        let n = len.min(out.len());
        out[..n].copy_from_slice(&self.rx_bufs.as_slice()[i * BUF..i * BUF + n]);
        self.rx.write32(i * 16 + 8, 0);
        self.rx.write32(i * 16 + 12, 0);
        self.mmio.write32(RDT, i as u32);
        self.rx_cur = (i + 1) % NRX;
        self.rx_packets += 1;
        (errors == 0 && status & 2 != 0).then_some(n).or(Some(0))
    }

    fn counters(&self) -> (u64, u64) {
        (self.rx_packets, self.tx_packets)
    }
}
