//! Realtek RTL8111/8168/8169 gigabit family (the usual laptop Ethernet chip
//! next to Intel's I219), polled, 16-byte descriptors.

use rt::hw::{Dma, Mmio, PciDev};
use rt::time;

use crate::nic::Driver;

const MAR0: usize = 0x08;
const TNPDS: usize = 0x20;
const CHIP_CMD: usize = 0x37;
const TX_POLL: usize = 0x38;
const INTR_MASK: usize = 0x3C;
const INTR_STATUS: usize = 0x3E;
/// Receive OK, receive error, no free descriptor, link change, FIFO overflow.
const RX_INTERRUPTS: u16 = (1 << 0) | (1 << 1) | (1 << 4) | (1 << 5) | (1 << 6);
const TX_CONFIG: usize = 0x40;
const RX_CONFIG: usize = 0x44;
const CFG9346: usize = 0x50;
const PHY_STATUS: usize = 0x6C;
const RX_MAX_SIZE: usize = 0xDA;
const RDSAR: usize = 0xE4;
const MAX_TX_SIZE: usize = 0xEC;

const CMD_RESET: u8 = 0x10;
const CMD_RX: u8 = 0x08;
const CMD_TX: u8 = 0x04;

const OWN: u32 = 1 << 31;
const EOR: u32 = 1 << 30;
const FS: u32 = 1 << 29;
const LS: u32 = 1 << 28;

const NRX: usize = 32;
const NTX: usize = 32;
const BUF: usize = 2048;

pub struct Rtl8169 {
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

impl Rtl8169 {
    pub fn new(dev: &PciDev) -> Option<Rtl8169> {
        let bar = (0..6).find(|&b| dev.bar_size[b] >= 256 && !dev.is_io(b))?;
        dev.enable(true, false, true);
        let mmio = dev.map(bar)?;
        mmio.write8(CHIP_CMD, CMD_RESET);
        for _ in 0..100 {
            if mmio.read8(CHIP_CMD) & CMD_RESET == 0 {
                break;
            }
            time::sleep_ms(1);
        }
        let mut mac = [0u8; 6];
        for (i, b) in mac.iter_mut().enumerate() {
            *b = mmio.read8(i);
        }

        let rx = Dma::alloc(NRX * 16)?;
        let tx = Dma::alloc(NTX * 16)?;
        let rx_bufs = Dma::alloc(NRX * BUF)?;
        let tx_bufs = Dma::alloc(NTX * BUF)?;
        for i in 0..NRX {
            let eor = if i == NRX - 1 { EOR } else { 0 };
            rx.write32(i * 16 + 4, 0);
            rx.write64(i * 16 + 8, rx_bufs.phys + (i * BUF) as u64);
            rx.write32(i * 16, OWN | eor | BUF as u32);
        }
        for i in 0..NTX {
            let eor = if i == NTX - 1 { EOR } else { 0 };
            tx.write32(i * 16, eor);
            tx.write32(i * 16 + 4, 0);
            tx.write64(i * 16 + 8, tx_bufs.phys + (i * BUF) as u64);
        }

        mmio.write8(CFG9346, 0xC0);
        mmio.write16(INTR_MASK, 0);
        mmio.write16(INTR_STATUS, 0xFFFF);
        mmio.write16(RX_MAX_SIZE, BUF as u16);
        mmio.write8(MAX_TX_SIZE, 0x3B);
        mmio.write32(TNPDS, tx.phys as u32);
        mmio.write32(TNPDS + 4, (tx.phys >> 32) as u32);
        mmio.write32(RDSAR, rx.phys as u32);
        mmio.write32(RDSAR + 4, (rx.phys >> 32) as u32);
        mmio.write8(CHIP_CMD, CMD_RX | CMD_TX);
        // IFG 96 bit, unlimited DMA burst; accept broadcast, multicast, own MAC
        mmio.write32(TX_CONFIG, (3 << 24) | (7 << 8));
        mmio.write32(RX_CONFIG, (7 << 13) | (7 << 8) | 0x0E);
        mmio.write32(MAR0, 0xFFFF_FFFF);
        mmio.write32(MAR0 + 4, 0xFFFF_FFFF);
        mmio.write8(CFG9346, 0x00);

        Some(Rtl8169 { mmio, rx, tx, rx_bufs, tx_bufs, rx_cur: 0, tx_cur: 0, mac, rx_packets: 0, tx_packets: 0 })
    }
}

impl Driver for Rtl8169 {
    fn mac(&self) -> [u8; 6] {
        self.mac
    }

    fn enable_interrupts(&mut self) -> bool {
        self.mmio.write16(INTR_STATUS, 0xFFFF);
        self.mmio.write16(INTR_MASK, RX_INTERRUPTS);
        true
    }

    fn ack_interrupts(&mut self) {
        let status = self.mmio.read16(INTR_STATUS);
        self.mmio.write16(INTR_STATUS, status);
    }

    fn link(&self) -> (bool, u32, bool) {
        let phy = self.mmio.read8(PHY_STATUS);
        let speed = if phy & (1 << 4) != 0 {
            1000
        } else if phy & (1 << 3) != 0 {
            100
        } else {
            10
        };
        (phy & (1 << 1) != 0, speed, phy & 1 != 0)
    }

    fn send(&mut self, frame: &[u8]) -> bool {
        let i = self.tx_cur;
        if self.tx.read32(i * 16) & OWN != 0 {
            return false;
        }
        let len = frame.len().clamp(60, BUF);
        let buf = &mut self.tx_bufs.as_mut_slice()[i * BUF..i * BUF + len];
        buf.fill(0);
        buf[..frame.len().min(len)].copy_from_slice(&frame[..frame.len().min(len)]);
        let eor = if i == NTX - 1 { EOR } else { 0 };
        self.tx.write32(i * 16 + 4, 0);
        self.tx.write32(i * 16, OWN | eor | FS | LS | len as u32);
        self.tx_cur = (i + 1) % NTX;
        self.mmio.write8(TX_POLL, 0x40);
        self.tx_packets += 1;
        true
    }

    fn recv(&mut self, out: &mut [u8]) -> Option<usize> {
        let i = self.rx_cur;
        let opts = self.rx.read32(i * 16);
        if opts & OWN != 0 {
            return None;
        }
        let len = (opts & 0x3FFF) as usize;
        let good = opts & (FS | LS) == (FS | LS) && opts & (1 << 21) == 0 && len > 4;
        let n = if good { (len - 4).min(out.len()) } else { 0 };
        out[..n].copy_from_slice(&self.rx_bufs.as_slice()[i * BUF..i * BUF + n]);
        let eor = if i == NRX - 1 { EOR } else { 0 };
        self.rx.write32(i * 16 + 4, 0);
        self.rx.write32(i * 16, OWN | eor | BUF as u32);
        self.rx_cur = (i + 1) % NRX;
        self.rx_packets += 1;
        Some(n)
    }

    fn counters(&self) -> (u64, u64) {
        (self.rx_packets, self.tx_packets)
    }
}
