#![no_std]
#![no_main]

//! i2chidd: HID over I2C (laptop touchpads, I2C mice and similar) on Intel
//! LPSS DesignWare I2C controllers, as a userspace driver.
//!
//! Without an AML interpreter the device is located by probing: slave
//! addresses come from I2cSerialBus descriptors in the ACPI tables plus the
//! usual touchpad addresses; a device answers with a 30 byte HID descriptor
//! at register 0x20 (Synaptics, Alps), 0x01 (Elan, Goodix, FocalTech) or 0x00.
//! The interrupt line (a GPIO) is not used: input reports are polled.

extern crate alloc;

mod acpi;
mod dw;
mod hid;
mod touch;

use alloc::vec::Vec;

use rt::println;
use rt::time;

use dw::Controller;
use hid::{Descriptor, Kind};

rt::entry!(main);

const COMMON_ADDRS: [u16; 12] = [0x2C, 0x15, 0x2A, 0x10, 0x14, 0x20, 0x38, 0x24, 0x09, 0x41, 0x5D, 0x4B];
const DESC_REGS: [u16; 3] = [0x20, 0x01, 0x00];

const OP_RESET: u8 = 1;
const OP_SET_REPORT: u8 = 3;
const OP_SET_POWER: u8 = 8;
const REPORT_FEATURE: u8 = 3;

struct HidDesc {
    report_desc_len: u16,
    report_desc_reg: u16,
    max_input: u16,
    command_reg: u16,
    data_reg: u16,
    vendor: u16,
    product: u16,
}

fn le16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn probe(c: &Controller, addr: u16, reg: u16) -> Option<HidDesc> {
    let b = c.transfer(addr, &reg.to_le_bytes(), 30).ok()?;
    if le16(&b, 0) != 30 || le16(&b, 2) != 0x0100 {
        return None;
    }
    let d = HidDesc {
        report_desc_len: le16(&b, 4),
        report_desc_reg: le16(&b, 6),
        max_input: le16(&b, 10),
        command_reg: le16(&b, 16),
        data_reg: le16(&b, 18),
        vendor: le16(&b, 20),
        product: le16(&b, 22),
    };
    (d.report_desc_len > 0 && d.max_input >= 2 && d.max_input <= 1024).then_some(d)
}

struct Device<'a> {
    bus: &'a Controller,
    addr: u16,
    desc: HidDesc,
}

impl Device<'_> {
    fn command(&self, opcode: u8, low: u8, extra: &[u8]) -> bool {
        let mut buf = Vec::with_capacity(4 + extra.len());
        buf.extend_from_slice(&self.desc.command_reg.to_le_bytes());
        buf.push(low);
        buf.push(opcode);
        buf.extend_from_slice(extra);
        self.bus.write(self.addr, &buf).is_ok()
    }

    fn set_power(&self, on: bool) -> bool {
        self.command(OP_SET_POWER, if on { 0 } else { 1 }, &[])
    }

    fn reset(&self) -> bool {
        if !self.command(OP_RESET, 0, &[]) {
            return false;
        }
        time::sleep_ms(100);
        // reset acknowledgement: an empty input report
        let _ = self.bus.transfer(self.addr, &[], 2);
        true
    }

    /// SET_REPORT(feature): `report` starts with the report ID.
    fn set_feature(&self, id: u8, report: &[u8]) -> bool {
        let mut extra = Vec::new();
        let low = (REPORT_FEATURE << 4) | if id >= 15 { 0x0F } else { id };
        if id >= 15 {
            extra.push(id);
        }
        extra.extend_from_slice(&self.desc.data_reg.to_le_bytes());
        let payload: &[u8] = if id == 0 { &report[1..] } else { report };
        let len = (2 + payload.len()) as u16;
        extra.extend_from_slice(&len.to_le_bytes());
        extra.extend_from_slice(payload);
        self.command(OP_SET_REPORT, low, &extra)
    }

    fn report_descriptor(&self) -> Option<Vec<u8>> {
        self.bus
            .transfer(self.addr, &self.desc.report_desc_reg.to_le_bytes(), self.desc.report_desc_len as usize)
            .ok()
    }

    /// One input report without the length prefix, None when nothing new.
    fn read_input(&self) -> Option<Vec<u8>> {
        let b = self.bus.transfer(self.addr, &[], self.desc.max_input as usize).ok()?;
        let len = le16(&b, 0) as usize;
        if len <= 2 || len > b.len() {
            return None;
        }
        Some(b[2..len].to_vec())
    }
}

/// Switches a precision touchpad from mouse emulation to multi-touch
/// reports: Input Mode = 3, and both surface and button reporting on.
fn enable_touch_mode(dev: &Device, d: &Descriptor) -> bool {
    let Some(mode) = d.fields.iter().find(|f| f.kind == Kind::Feature && f.is(hid::PAGE_DIGITIZER, hid::USAGE_INPUT_MODE)) else {
        return false;
    };
    let mut ok = write_feature(dev, d, mode.report_id, &[(hid::USAGE_INPUT_MODE, 3)]);
    let selective: Vec<_> = d
        .fields
        .iter()
        .filter(|f| f.kind == Kind::Feature && (f.is(hid::PAGE_DIGITIZER, hid::USAGE_SURFACE_SWITCH) || f.is(hid::PAGE_DIGITIZER, hid::USAGE_BUTTON_SWITCH)))
        .map(|f| f.report_id)
        .collect();
    if let Some(&id) = selective.first() {
        ok &= write_feature(dev, d, id, &[(hid::USAGE_SURFACE_SWITCH, 1), (hid::USAGE_BUTTON_SWITCH, 1)]);
    }
    ok
}

fn write_feature(dev: &Device, d: &Descriptor, id: u8, values: &[(u16, u32)]) -> bool {
    let len = d.report_len(Kind::Feature, id).max(2);
    let mut buf = alloc::vec![0u8; len];
    buf[0] = id;
    for f in d.fields.iter().filter(|f| f.kind == Kind::Feature && f.report_id == id && f.page == hid::PAGE_DIGITIZER) {
        let Some(&(_, v)) = values.iter().find(|(u, _)| *u == f.usage) else { continue };
        for i in 0..f.size.min(32) {
            let bit = f.bit + i;
            if (v >> i) & 1 != 0 {
                if let Some(byte) = buf.get_mut((bit / 8) as usize) {
                    *byte |= 1 << (bit % 8);
                }
            }
        }
    }
    dev.set_feature(id, &buf)
}

enum Driver {
    Touchpad(touch::Touchpad),
    Mouse(touch::Mouse),
}

fn main() {
    let buses = dw::find_all();
    if buses.is_empty() {
        println!("[i2chidd] brak kontrolerów I2C Intel LPSS");
        return;
    }
    let hints = acpi::scan();
    let mut addrs = hints.addresses.clone();
    for a in COMMON_ADDRS {
        if !addrs.contains(&a) {
            addrs.push(a);
        }
    }
    println!(
        "[i2chidd] {} kontroler(y) I2C, adresy z ACPI: {}{}",
        buses.len(),
        hints.addresses.len(),
        if hints.declares_hid { ", ACPI deklaruje urządzenie HID-over-I2C" } else { "" }
    );

    let mut found: Option<(usize, u16, HidDesc)> = None;
    'search: for (bi, bus) in buses.iter().enumerate() {
        for &addr in &addrs {
            for reg in DESC_REGS {
                if let Some(d) = probe(bus, addr, reg) {
                    found = Some((bi, addr, d));
                    break 'search;
                }
            }
        }
    }
    let Some((bi, addr, desc)) = found else {
        println!("[i2chidd] nie znaleziono urządzenia HID na I2C (sprawdzono {} adresów na {} magistralach)", addrs.len(), buses.len());
        return;
    };
    let dev = Device { bus: &buses[bi], addr, desc };
    println!(
        "[i2chidd] {:04x}:{:04x} na {} adres 0x{:02x}",
        dev.desc.vendor, dev.desc.product, buses[bi].name, addr
    );
    dev.set_power(true);
    time::sleep_ms(1);
    dev.reset();
    let Some(raw) = dev.report_descriptor() else {
        println!("[i2chidd] nie udało się odczytać deskryptora raportów");
        return;
    };
    let d = hid::parse(&raw);

    let mut driver = match touch::Touchpad::from(&d) {
        Some(t) if enable_touch_mode(&dev, &d) => {
            println!("[i2chidd] touchpad precyzyjny (raport {}), gesty: tap, 2 palce = przewijanie", t.report_id());
            Driver::Touchpad(t)
        }
        _ => match touch::Mouse::from(&d) {
            Some(m) => {
                println!("[i2chidd] tryb myszy (emulacja)");
                Driver::Mouse(m)
            }
            None => {
                println!("[i2chidd] nieobsługiwany typ urządzenia HID");
                return;
            }
        },
    };

    let _ = rt::proc::nice(0, -5);
    let mut idle_since = time::now_ms();
    loop {
        match dev.read_input() {
            Some(r) => {
                idle_since = time::now_ms();
                match &mut driver {
                    Driver::Touchpad(t) => t.report(&r),
                    Driver::Mouse(m) => m.report(&r),
                }
            }
            None => {
                // fast while in use, slower when the pad has been idle
                let idle = time::now_ms().saturating_sub(idle_since);
                time::sleep_ms(if idle < 500 { 2 } else { 10 });
            }
        }
    }
}
