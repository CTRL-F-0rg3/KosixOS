//! Intel 8254x / 82574 / I217 / I218 / I219 (e1000, e1000e) with legacy
//! descriptors, polled. One driver covers QEMU's e1000/e1000e and the
//! "Intel Ethernet Connection I219" found in most Intel laptops.

use rt::hw::{Dma, Mmio, PciDev};
use rt::time;

use crate::nic::Driver;

const CTRL: usize = 0x0000;
const STATUS: usize = 0x0008;
const EERD: usize = 0x0014;
const CTRL_EXT: usize = 0x0018;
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

const RCTL_EN: u32 = 1 << 1;
const RCTL_BAM: u32 = 1 << 15;
const RCTL_SECRC: u32 = 1 << 26;
const TCTL_EN: u32 = 1 << 1;
const TCTL_PSP: u32 = 1 << 3;

const NRX: usize = 32;
const NTX: usize = 32;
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

impl E1000 {
    pub fn new(dev: &PciDev, modern: bool) -> Option<E1000> {
        dev.enable(true, false, true);
        let mmio = dev.map(0)?;
        mmio.write32(IMC, 0xFFFF_FFFF);
        mmio.write32(RCTL, 0);
        mmio.write32(TCTL, TCTL_PSP);
        time::sleep_ms(10);
        mmio.write32(CTRL, mmio.read32(CTRL) | CTRL_RST);
        time::sleep_ms(20);
        for _ in 0..1000 {
            if mmio.read32(CTRL) & CTRL_RST == 0 {
                break;
            }
            time::sleep_ms(1);
        }
        mmio.write32(IMC, 0xFFFF_FFFF);
        mmio.read32(ICR);
        let ctrl = mmio.read32(CTRL);
        mmio.write32(CTRL, (ctrl | CTRL_SLU | CTRL_ASDE) & !(CTRL_LRST | CTRL_PHY_RST));
        // drivers own the device from here on (DRV_LOAD)
        mmio.write32(CTRL_EXT, mmio.read32(CTRL_EXT) | (1 << 28));

        let mut mac = [0u8; 6];
        let high = mmio.read32(RAH0);
        let low = mmio.read32(RAL0);
        if high & (1 << 31) != 0 && (low != 0 || high & 0xFFFF != 0) {
            mac = [low as u8, (low >> 8) as u8, (low >> 16) as u8, (low >> 24) as u8, high as u8, (high >> 8) as u8];
        } else {
            for i in 0..3 {
                let w = read_eeprom(&mmio, i, modern)?;
                mac[i as usize * 2] = w as u8;
                mac[i as usize * 2 + 1] = (w >> 8) as u8;
            }
            let low = u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]);
            mmio.write32(RAL0, low);
            mmio.write32(RAH0, u16::from_le_bytes([mac[4], mac[5]]) as u32 | (1 << 31));
        }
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
