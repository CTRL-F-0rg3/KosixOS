use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;

use rt::hw::{self, PciDev};

/// A NIC that can move Ethernet frames (polled).
pub trait Driver {
    fn mac(&self) -> [u8; 6];
    /// (link up, speed in Mb/s, full duplex)
    fn link(&self) -> (bool, u32, bool);
    fn send(&mut self, frame: &[u8]) -> bool;
    /// `Some(0)` means a frame was consumed but dropped (error/oversize).
    fn recv(&mut self, out: &mut [u8]) -> Option<usize>;
    fn counters(&self) -> (u64, u64);
    /// Frames already waiting to be received (only a loopback knows).
    fn pending(&self) -> bool {
        false
    }
    /// Turns on receive and link change interrupts; false when unsupported.
    fn enable_interrupts(&mut self) -> bool {
        false
    }
    /// Clears the interrupt causes, before the receive ring is drained.
    fn ack_interrupts(&mut self) {}
}

pub struct Link {
    pub up: bool,
    pub speed_mbps: u32,
    pub full_duplex: bool,
}

pub struct Nic {
    pub driver: &'static str,
    pub model: String,
    pub mac: Option<[u8; 6]>,
    pub link: Option<Link>,
}

const E1000_STATUS: usize = 0x0008;
const E1000_RAL0: usize = 0x5400;
const E1000_RAH0: usize = 0x5404;
const E1000_RAH_VALID: u32 = 1 << 31;

const VIRTIO_NET_S_LINK_UP: u16 = 1;
const VIRTIO_LEGACY_DEVICE_CFG: u16 = 0x14;

const RTL8139_MSR: u16 = 0x58;
const RTL8139_MSR_LINKB: u8 = 1 << 2;
const RTL8139_MSR_SPEED10: u8 = 1 << 3;
const RTL8169_PHY_STATUS: usize = 0x6C;

const E1000_IDS: [(u16, &str); 36] = [
    (0x100E, "82540EM"),
    (0x100F, "82545EM"),
    (0x10D3, "82574L"),
    (0x10EA, "82577LM"),
    (0x1502, "82579LM"),
    (0x1503, "82579V"),
    (0x153A, "I217-LM"),
    (0x15A3, "I218-V"),
    (0x156F, "I219-LM"),
    (0x15B8, "I219-V"),
    (0x0D4F, "I219-V"),
    (0x1533, "I210"),
    (0x1539, "I211"),
    (0x15F3, "I225-V"),
    (0x10D3, "82574L"),
    (0x153B, "I217-V"),
    (0x155A, "I218-LM"),
    (0x1559, "I218-V"),
    (0x15A0, "I218-LM"),
    (0x15A1, "I218-V"),
    (0x15A2, "I218-LM"),
    (0x15B7, "I219-LM"),
    (0x15B9, "I219-LM"),
    (0x15D7, "I219-LM"),
    (0x15D8, "I219-V"),
    (0x15E3, "I219-LM"),
    (0x15D6, "I219-V"),
    (0x15BB, "I219-LM"),
    (0x15BC, "I219-V"),
    (0x15BD, "I219-LM"),
    (0x15BE, "I219-V"),
    (0x15BF, "I219-LM"),
    (0x15C0, "I219-V"),
    (0x0D4E, "I219-LM"),
    (0x0D4C, "I219-LM"),
    (0x0D4D, "I219-V"),
];

fn mac_from(bytes: &[u8]) -> Option<[u8; 6]> {
    let mac: [u8; 6] = bytes.get(..6)?.try_into().ok()?;
    (mac != [0; 6] && mac != [0xFF; 6]).then_some(mac)
}

fn e1000(dev: &PciDev, model: &str) -> Nic {
    let driver = if dev.device == 0x1533 || dev.device == 0x1539 || dev.device == 0x15F3 { "igb/igc" } else { "e1000" };
    let mut nic = Nic { driver, model: format!("Intel {model}"), mac: None, link: None };
    dev.enable(true, false, false);
    let Some(mmio) = dev.map(0) else { return nic };
    let st = mmio.read32(E1000_STATUS);
    nic.link = Some(Link {
        up: st & (1 << 1) != 0,
        speed_mbps: match (st >> 6) & 3 {
            0 => 10,
            1 => 100,
            _ => 1000,
        },
        full_duplex: st & 1 != 0,
    });
    let high = mmio.read32(E1000_RAH0);
    if high & E1000_RAH_VALID != 0 {
        let low = mmio.read32(E1000_RAL0);
        let b = [low as u8, (low >> 8) as u8, (low >> 16) as u8, (low >> 24) as u8, high as u8, (high >> 8) as u8];
        nic.mac = mac_from(&b);
    }
    nic
}

fn virtio(dev: &PciDev) -> Nic {
    let mut nic = Nic { driver: "virtio-net", model: String::from("virtio-net"), mac: None, link: None };
    let status = |v: u16| Some(Link { up: v & VIRTIO_NET_S_LINK_UP != 0, speed_mbps: 0, full_duplex: true });
    if let Some(cfg) = dev.virtio_cap(hw::VIRTIO_DEVICE_CFG) {
        dev.enable(true, false, false);
        if let Some(mmio) = dev.map(cfg.bar) {
            nic.mac = mac_from(&mmio.bytes(cfg.offset, 6));
            nic.link = status(mmio.read16(cfg.offset + 6));
            return nic;
        }
    }
    if dev.is_io(0) {
        dev.enable(false, true, false);
        let base = dev.bar[0] as u16 + VIRTIO_LEGACY_DEVICE_CFG;
        let bytes: alloc::vec::Vec<u8> = (0..6).map(|i| hw::inb(base + i)).collect();
        nic.mac = mac_from(&bytes);
        nic.link = status(hw::inw(base + 6));
    }
    nic
}

fn rtl8139(dev: &PciDev) -> Nic {
    let mut nic = Nic { driver: "rtl8139", model: String::from("Realtek RTL8139"), mac: None, link: None };
    if !dev.is_io(0) {
        return nic;
    }
    dev.enable(false, true, false);
    let base = dev.bar[0] as u16;
    let bytes: alloc::vec::Vec<u8> = (0..6).map(|i| hw::inb(base + i)).collect();
    nic.mac = mac_from(&bytes);
    let msr = hw::inb(base + RTL8139_MSR);
    nic.link = Some(Link { up: msr & RTL8139_MSR_LINKB == 0, speed_mbps: if msr & RTL8139_MSR_SPEED10 != 0 { 10 } else { 100 }, full_duplex: false });
    nic
}

fn rtl8169(dev: &PciDev) -> Nic {
    let mut nic = Nic { driver: "r8169", model: format!("Realtek {:04x}", dev.device), mac: None, link: None };
    let bar = (0..6).find(|&b| dev.bar_size[b] > 0 && !dev.is_io(b));
    dev.enable(true, false, false);
    let Some(mmio) = bar.and_then(|b| dev.map(b)) else { return nic };
    nic.mac = mac_from(&mmio.bytes(0, 6));
    let phy = mmio.read8(RTL8169_PHY_STATUS);
    nic.link = Some(Link {
        up: phy & (1 << 1) != 0,
        speed_mbps: if phy & (1 << 4) != 0 {
            1000
        } else if phy & (1 << 3) != 0 {
            100
        } else {
            10
        },
        full_duplex: phy & 1 != 0,
    });
    nic
}

pub fn probe(dev: &PciDev) -> Option<Nic> {
    match (dev.vendor, dev.device) {
        (0x8086, d) => E1000_IDS.iter().find(|e| e.0 == d).map(|e| e1000(dev, e.1)),
        (0x1AF4, 0x1000 | 0x1041) => Some(virtio(dev)),
        (0x10EC, 0x8139) => Some(rtl8139(dev)),
        (0x10EC, 0x8161 | 0x8168 | 0x8169 | 0x8136) => Some(rtl8169(dev)),
        _ => None,
    }
}

/// Bring up a driver that can actually transmit and receive.
pub fn open(dev: &PciDev) -> Option<Box<dyn Driver>> {
    match (dev.vendor, dev.device) {
        (0x8086, 0x1533 | 0x1539 | 0x15F3) => None,
        (0x8086, 0x100E | 0x100F) => Some(Box::new(crate::e1000::E1000::new(dev, false)?)),
        (0x8086, d) if E1000_IDS.iter().any(|e| e.0 == d) => Some(Box::new(crate::e1000::E1000::new(dev, true)?)),
        (0x10EC, 0x8161 | 0x8168 | 0x8169 | 0x8136) => Some(Box::new(crate::rtl8169::Rtl8169::new(dev)?)),
        _ => None,
    }
}

pub fn mac_text(mac: &[u8; 6]) -> String {
    format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5])
}

pub struct Loopback {
    frames: alloc::collections::VecDeque<alloc::vec::Vec<u8>>,
    sent: u64,
}

impl Loopback {
    pub const MAC: [u8; 6] = [0x02, 0, 0, 0, 0, 1];

    pub fn new() -> Loopback {
        Loopback { frames: alloc::collections::VecDeque::new(), sent: 0 }
    }
}

impl Driver for Loopback {
    fn mac(&self) -> [u8; 6] {
        Self::MAC
    }

    fn link(&self) -> (bool, u32, bool) {
        (true, 0, true)
    }

    fn send(&mut self, frame: &[u8]) -> bool {
        self.sent += 1;
        self.frames.push_back(frame.to_vec());
        true
    }

    fn recv(&mut self, out: &mut [u8]) -> Option<usize> {
        let frame = self.frames.pop_front()?;
        let n = frame.len().min(out.len());
        out[..n].copy_from_slice(&frame[..n]);
        Some(n)
    }

    fn counters(&self) -> (u64, u64) {
        (self.sent, self.sent)
    }

    fn pending(&self) -> bool {
        !self.frames.is_empty()
    }
}
