use alloc::vec::Vec;

use crate::sys::*;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct PciDev {
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub irq: u8,
    pub vendor: u16,
    pub device: u16,
    pub class: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub revision: u8,
    pub bar_io: u32,
    pub bar: [u64; 6],
    pub bar_size: [u64; 6],
}

impl PciDev {
    pub fn bdf(&self) -> usize {
        (self.bus as usize) << 8 | (self.slot as usize) << 3 | self.func as usize
    }

    pub fn is_io(&self, bar: usize) -> bool {
        self.bar_io & (1 << bar) != 0
    }

    pub fn read(&self, off: u8) -> Option<u32> {
        let r = call4(SYS_PCI_CFG, self.bdf(), off as usize, 0, 0);
        (r >= 0).then_some(r as u32)
    }

    pub fn write(&self, off: u8, value: u32) -> bool {
        call4(SYS_PCI_CFG, self.bdf(), off as usize, value as usize, 1) == 0
    }

    pub fn enable(&self, memory: bool, io: bool, bus_master: bool) {
        let Some(cmd) = self.read(4) else { return };
        let bits = (io as u32) | (memory as u32) << 1 | (bus_master as u32) << 2;
        self.write(4, (cmd & 0xFFFF) | bits);
    }

    pub fn map(&self, bar: usize) -> Option<Mmio> {
        let r = call2(SYS_DEV_MAP, self.bdf(), bar);
        (r > 0).then(|| Mmio { base: r as usize, len: self.bar_size[bar] as usize })
    }

    pub fn capabilities(&self) -> Vec<(u8, u8)> {
        let mut caps = Vec::new();
        if self.read(4).is_none_or(|v| v & (1 << 20) == 0) {
            return caps;
        }
        let mut ptr = self.read(0x34).map_or(0, |v| (v & 0xFC) as u8);
        while ptr != 0 && caps.len() < 48 {
            let Some(head) = self.read(ptr) else { break };
            caps.push((ptr, head as u8));
            ptr = ((head >> 8) & 0xFC) as u8;
        }
        caps
    }

    pub fn virtio_cap(&self, cfg_type: u8) -> Option<VirtioRegion> {
        self.capabilities().into_iter().filter(|c| c.1 == PCI_CAP_VENDOR).find_map(|(ptr, _)| {
            let head = self.read(ptr)?;
            ((head >> 24) as u8 == cfg_type).then_some(())?;
            Some(VirtioRegion { bar: (self.read(ptr + 4)? & 0xFF) as usize, offset: self.read(ptr + 8)? as usize, len: self.read(ptr + 12)? as usize })
        })
    }

    pub fn location(&self) -> alloc::string::String {
        alloc::format!("{:02x}:{:02x}.{}", self.bus, self.slot, self.func)
    }
}

pub const PCI_CAP_VENDOR: u8 = 0x09;
pub const VIRTIO_COMMON_CFG: u8 = 1;
pub const VIRTIO_NOTIFY_CFG: u8 = 2;
pub const VIRTIO_ISR_CFG: u8 = 3;
pub const VIRTIO_DEVICE_CFG: u8 = 4;

#[derive(Clone, Copy, Debug)]
pub struct VirtioRegion {
    pub bar: usize,
    pub offset: usize,
    pub len: usize,
}

pub fn pci_devices() -> Vec<PciDev> {
    let mut buf = alloc::vec![PciDev::default(); 128];
    let r = call2(SYS_PCI_LIST, buf.as_mut_ptr() as usize, buf.len());
    buf.truncate(if r > 0 { (r as usize).min(128) } else { 0 });
    buf
}

/// Maps a chipset MMIO range that is not a PCI BAR (controllers the
/// firmware describes only in ACPI). The kernel allows page-aligned ranges
/// up to 64 KiB in the 0xFE000000 window.
pub fn map_phys(phys: u64, len: usize) -> Option<Mmio> {
    let r = call3(SYS_DEV_MAP, 0xFFFF_FFFF, phys as usize, len);
    (r > 0).then(|| Mmio { base: r as usize, len })
}

pub const USB_INFO_IFACES: usize = 8;
const USB_MAX: usize = 64;

/// Which kernel driver took a USB device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbDriver {
    None,
    Hub,
    Hid,
    Storage,
    Net,
    Bluetooth,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct UsbDev {
    pub vendor: u16,
    pub product: u16,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub speed: u8,
    pub port: u8,
    pub depth: u8,
    driver: u8,
    iface_count: u8,
    ifaces: [[u8; 3]; USB_INFO_IFACES],
}

impl UsbDev {
    pub fn driver(&self) -> UsbDriver {
        match self.driver {
            1 => UsbDriver::Hub,
            2 => UsbDriver::Hid,
            3 => UsbDriver::Storage,
            4 => UsbDriver::Net,
            5 => UsbDriver::Bluetooth,
            _ => UsbDriver::None,
        }
    }

    /// (class, subclass, protocol) of each interface.
    pub fn interfaces(&self) -> &[[u8; 3]] {
        &self.ifaces[..(self.iface_count as usize).min(USB_INFO_IFACES)]
    }

    pub fn speed_name(&self) -> &'static str {
        match self.speed {
            1 => "12 Mb/s",
            2 => "1.5 Mb/s",
            3 => "480 Mb/s",
            4 => "5 Gb/s",
            0 => "?",
            _ => "10+ Gb/s",
        }
    }
}

pub fn usb_devices() -> Vec<UsbDev> {
    let mut buf = alloc::vec![UsbDev::default(); USB_MAX];
    let r = call2(SYS_USB_LIST, buf.as_mut_ptr() as usize, buf.len());
    buf.truncate(if r > 0 { (r as usize).min(USB_MAX) } else { 0 });
    buf
}

pub struct Mmio {
    pub base: usize,
    pub len: usize,
}

impl Mmio {
    pub fn read64(&self, off: usize) -> u64 {
        if off + 8 > self.len {
            return u64::MAX;
        }
        unsafe { core::ptr::read_volatile((self.base + off) as *const u64) }
    }

    pub fn write64(&self, off: usize, v: u64) {
        if off + 8 <= self.len {
            unsafe { core::ptr::write_volatile((self.base + off) as *mut u64, v) }
        }
    }

    pub fn read8(&self, off: usize) -> u8 {
        if off >= self.len {
            return 0xFF;
        }
        unsafe { core::ptr::read_volatile((self.base + off) as *const u8) }
    }

    pub fn read16(&self, off: usize) -> u16 {
        if off + 2 > self.len {
            return 0xFFFF;
        }
        unsafe { core::ptr::read_volatile((self.base + off) as *const u16) }
    }

    pub fn read32(&self, off: usize) -> u32 {
        if off + 4 > self.len {
            return 0xFFFF_FFFF;
        }
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    pub fn write8(&self, off: usize, v: u8) {
        if off < self.len {
            unsafe { core::ptr::write_volatile((self.base + off) as *mut u8, v) }
        }
    }

    pub fn write16(&self, off: usize, v: u16) {
        if off + 2 <= self.len {
            unsafe { core::ptr::write_volatile((self.base + off) as *mut u16, v) }
        }
    }

    pub fn write32(&self, off: usize, v: u32) {
        if off + 4 <= self.len {
            unsafe { core::ptr::write_volatile((self.base + off) as *mut u32, v) }
        }
    }

    pub fn bytes(&self, off: usize, len: usize) -> Vec<u8> {
        (off..off + len).map(|i| self.read8(i)).collect()
    }
}

pub fn inb(port: u16) -> u8 {
    call3(SYS_PIO, 0, port as usize, 0) as u8
}

pub fn inw(port: u16) -> u16 {
    call3(SYS_PIO, 1, port as usize, 0) as u16
}

pub fn inl(port: u16) -> u32 {
    call3(SYS_PIO, 2, port as usize, 0) as u32
}

pub fn outb(port: u16, v: u8) {
    call3(SYS_PIO, 3, port as usize, v as usize);
}

pub fn outw(port: u16, v: u16) {
    call3(SYS_PIO, 4, port as usize, v as usize);
}

pub fn outl(port: u16, v: u32) {
    call3(SYS_PIO, 5, port as usize, v as usize);
}

pub fn irq_claim(irq: u8) -> bool {
    call2(SYS_IRQ, 0, irq as usize) == 0
}

pub fn irq_release(irq: u8) {
    call2(SYS_IRQ, 2, irq as usize);
}

/// Routes the device's message signalled interrupt to this process and
/// returns its line for `irq_wait`. It also ends a wait for scheme requests.
pub fn irq_claim_msi(dev: &PciDev) -> Option<u8> {
    let r = call2(SYS_IRQ, 3, dev.bdf());
    (r >= 0).then_some(r as u8)
}

pub fn irq_wait(mask: u32, timeout_ns: u64) -> u32 {
    let r = call3(SYS_IRQ, 1, mask as usize, timeout_ns as usize);
    if r > 0 { r as u32 } else { 0 }
}

/// Copy of an ACPI table ("DSDT", "SSDT", "APIC"...); `index` picks among
/// tables sharing a signature.
pub fn acpi_table(sig: &[u8; 4], index: usize) -> Option<Vec<u8>> {
    let code = u32::from_le_bytes(*sig) as usize;
    let len = call4(SYS_ACPI_TABLE, code, index, 0, 0);
    if len <= 0 {
        return None;
    }
    let mut buf = alloc::vec![0u8; len as usize];
    let r = call4(SYS_ACPI_TABLE, code, index, buf.as_mut_ptr() as usize, buf.len());
    (r == len).then_some(buf)
}

pub fn input_push(kind: u8, code: u16, value: i32) -> bool {
    call3(SYS_INPUT_PUSH, kind as usize, code as usize, value as u32 as usize) == 0
}

/// Physically contiguous, zeroed memory a device can DMA into.
pub struct Dma {
    pub virt: usize,
    pub phys: u64,
    pub len: usize,
}

impl Dma {
    pub fn alloc(len: usize) -> Option<Dma> {
        let mut phys = 0u64;
        let r = call2(SYS_DMA_ALLOC, len, &mut phys as *mut u64 as usize);
        (r > 0).then_some(Dma { virt: r as usize, phys, len })
    }

    pub fn as_slice(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.virt as *const u8, self.len) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.virt as *mut u8, self.len) }
    }

    pub fn read32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.virt + off) as *const u32) }
    }

    pub fn write32(&self, off: usize, v: u32) {
        unsafe { core::ptr::write_volatile((self.virt + off) as *mut u32, v) }
    }

    pub fn read64(&self, off: usize) -> u64 {
        unsafe { core::ptr::read_volatile((self.virt + off) as *const u64) }
    }

    pub fn write64(&self, off: usize, v: u64) {
        unsafe { core::ptr::write_volatile((self.virt + off) as *mut u64, v) }
    }
}

pub const PKT_MAX_LEN: usize = 2048;
const PKT_MAX_DEVS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PktKind {
    Ethernet,
    Hci,
    Other,
}

/// HCI packet types (H4 indicators).
pub const HCI_COMMAND: u8 = 1;
pub const HCI_ACL: u8 = 2;
pub const HCI_EVENT: u8 = 4;

/// A packet device of a kernel driver: a USB network adapter or a
/// Bluetooth adapter. Unplugged devices stay listed as not present.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PktDev {
    kind: u8,
    flags: u8,
    generation: u16,
    pub addr: [u8; 6],
    pub vendor: u16,
    pub product: u16,
    reserved: u16,
    driver: [u8; 12],
    model: [u8; 40],
    #[doc(hidden)]
    pub slot: u8,
}

fn c_str(b: &[u8]) -> &str {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..end]).unwrap_or("")
}

impl PktDev {
    pub fn kind(&self) -> PktKind {
        match self.kind {
            1 => PktKind::Ethernet,
            2 => PktKind::Hci,
            _ => PktKind::Other,
        }
    }
    pub fn present(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn link(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn driver(&self) -> &str {
        c_str(&self.driver)
    }
    pub fn model(&self) -> &str {
        c_str(&self.model)
    }
    /// Stays the same for one plug-in of one adapter.
    pub fn handle(&self) -> usize {
        self.slot as usize | (self.generation as usize) << 8
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawPkt([u8; 68]);

/// Every packet device registered since boot (present or not).
pub fn pkt_devices() -> Vec<PktDev> {
    let mut raw = [RawPkt([0; 68]); PKT_MAX_DEVS];
    let r = call2(SYS_PKT_LIST, raw.as_mut_ptr() as usize, PKT_MAX_DEVS);
    let n = if r > 0 { (r as usize).min(PKT_MAX_DEVS) } else { 0 };
    let mut out = Vec::new();
    for (slot, r) in raw[..n].iter().enumerate() {
        // SAFETY: PktDev starts with the 68-byte kernel layout and holds only
        // integers, so any bytes (zeroes included) make a valid value.
        let mut d: PktDev = unsafe { core::mem::zeroed() };
        unsafe { core::ptr::copy_nonoverlapping(r.0.as_ptr(), &mut d as *mut PktDev as *mut u8, 68) };
        d.slot = slot as u8;
        if d.generation != 0 {
            out.push(d);
        }
    }
    out
}

/// Ok(true) sent, Ok(false) the device is busy, Err(E_DEAD) it is gone.
pub fn pkt_send(handle: usize, kind: u8, data: &[u8]) -> core::result::Result<bool, isize> {
    match call4(SYS_PKT_SEND, handle, kind as usize, data.as_ptr() as usize, data.len()) {
        0 => Ok(true),
        E_AGAIN => Ok(false),
        e => Err(e),
    }
}

/// Ok(None) when nothing is waiting, Ok(Some((type, len))) for one packet.
pub fn pkt_recv(handle: usize, buf: &mut [u8]) -> core::result::Result<Option<(u8, usize)>, isize> {
    let r = call3(SYS_PKT_RECV, handle, buf.as_mut_ptr() as usize, buf.len());
    if r < 0 {
        return Err(r);
    }
    if r == 0 {
        return Ok(None);
    }
    Ok(Some(((r as usize >> 32) as u8, r as usize & 0xFFFF_FFFF)))
}
