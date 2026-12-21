//! One HID-over-I2C device: its HID descriptor, the commands of the
//! HID over I2C protocol and the driver chosen for its reports.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use rt::time;

use crate::dw::{Controller, I2cError};
use crate::hid::{self, Descriptor, Kind};
use crate::touch::{Mouse, Touchpad};
use crate::{detail, say};

const DESC_REGS: [u16; 3] = [0x20, 0x01, 0x00];

const OP_RESET: u8 = 1;
const OP_SET_REPORT: u8 = 3;
const OP_SET_POWER: u8 = 8;
const REPORT_FEATURE: u8 = 3;
const INPUT_MODE_TOUCHPAD: u32 = 3;

pub struct HidDesc {
    pub reg: u16,
    pub report_desc_len: u16,
    pub report_desc_reg: u16,
    pub input_reg: u16,
    pub max_input: u16,
    pub command_reg: u16,
    pub data_reg: u16,
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
}

fn le16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

pub enum Probe {
    Found(HidDesc),
    Absent,
    /// Something acknowledged the address but gave no HID descriptor.
    Other(String),
}

/// Looks for a HID descriptor at every register devices are known to use.
pub fn probe(bus: &Controller, addr: u16) -> Probe {
    let mut last: Option<String> = None;
    for reg in DESC_REGS {
        match bus.transfer(addr, &reg.to_le_bytes(), 30) {
            Err(I2cError::Nack) if last.is_none() => return Probe::Absent,
            Err(e) => last = Some(alloc::format!("rej. {reg:#x}: {}", e.describe())),
            Ok(b) => match parse_hid_desc(reg, &b) {
                Ok(d) => return Probe::Found(d),
                Err(why) => last = Some(alloc::format!("rej. {reg:#x}: {why}")),
            },
        }
    }
    Probe::Other(last.unwrap_or_default())
}

fn parse_hid_desc(reg: u16, b: &[u8]) -> Result<HidDesc, String> {
    if le16(b, 0) != 30 || le16(b, 2) != 0x0100 {
        return Err(alloc::format!("nie deskryptor HID: {}", crate::trace::hex(&b[..8])));
    }
    let d = HidDesc {
        reg,
        report_desc_len: le16(b, 4),
        report_desc_reg: le16(b, 6),
        input_reg: le16(b, 8),
        max_input: le16(b, 10),
        command_reg: le16(b, 16),
        data_reg: le16(b, 18),
        vendor: le16(b, 20),
        product: le16(b, 22),
        version: le16(b, 24),
    };
    if d.report_desc_len == 0 || d.max_input < 2 || d.max_input > 1024 {
        return Err(alloc::format!("nieprawidłowe długości: deskryptor {} B, raport {} B", d.report_desc_len, d.max_input));
    }
    Ok(d)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Auto,
    Mouse,
    Touch,
}

pub enum Driver {
    Touchpad(Touchpad),
    Mouse(Mouse),
    /// Touch mode could not be confirmed: decode whichever reports arrive,
    /// multi-touch ones still get gestures.
    Both(Touchpad, Mouse),
    Ignored(String),
}

pub struct Device {
    pub bus: usize,
    pub addr: u16,
    pub desc: HidDesc,
    pub report_desc: Vec<u8>,
    pub parsed: Descriptor,
    pub driver: Driver,
    pub reports: u64,
    pub read_errors: u64,
    pub touch_mode_ok: Option<bool>,
}

impl Device {
    pub fn attach(bus: &Controller, bus_index: usize, addr: u16, desc: HidDesc, mode: Mode) -> Device {
        let mut dev = Device {
            bus: bus_index,
            addr,
            desc,
            report_desc: Vec::new(),
            parsed: hid::parse(&[]),
            driver: Driver::Ignored("jeszcze nie skonfigurowane".into()),
            reports: 0,
            read_errors: 0,
            touch_mode_ok: None,
        };
        say!(
            "{:04x}:{:04x} na {} adres 0x{:02x} (deskryptor pod {:#x}, raport max {} B)",
            dev.desc.vendor,
            dev.desc.product,
            bus.name,
            addr,
            dev.desc.reg,
            dev.desc.max_input
        );
        dev.power_on(bus);
        match dev.read_report_descriptor(bus) {
            Ok(raw) => {
                dev.parsed = hid::parse(&raw);
                dev.report_desc = raw;
                dev.reconfigure(bus, mode);
            }
            Err(e) => {
                say!("nie udało się odczytać deskryptora raportów: {}", e.describe());
                dev.driver = Driver::Ignored(alloc::format!("brak deskryptora raportów ({})", e.describe()));
            }
        }
        dev
    }

    fn power_on(&self, bus: &Controller) {
        if let Err(e) = self.command(bus, OP_SET_POWER, 0, &[]) {
            say!("SET_POWER(on): {}", e.describe());
        }
        time::sleep_ms(1);
        self.reset(bus);
    }

    pub fn reset(&self, bus: &Controller) {
        if let Err(e) = self.command(bus, OP_RESET, 0, &[]) {
            say!("RESET: {}", e.describe());
            return;
        }
        time::sleep_ms(100);
        match bus.transfer(self.addr, &[], 2) {
            Ok(ack) => detail!("potwierdzenie resetu: {}", crate::trace::hex(&ack)),
            Err(e) => say!("brak potwierdzenia resetu: {}", e.describe()),
        }
    }

    fn command(&self, bus: &Controller, opcode: u8, low: u8, extra: &[u8]) -> Result<(), I2cError> {
        let mut buf = Vec::with_capacity(4 + extra.len());
        buf.extend_from_slice(&self.desc.command_reg.to_le_bytes());
        buf.push(low);
        buf.push(opcode);
        buf.extend_from_slice(extra);
        bus.write(self.addr, &buf)
    }

    /// SET_REPORT(feature): `report` starts with the report ID.
    fn set_feature(&self, bus: &Controller, id: u8, report: &[u8]) -> Result<(), I2cError> {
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
        detail!("SET_REPORT feature {id}: {}", crate::trace::hex(payload));
        self.command(bus, OP_SET_REPORT, low, &extra)
    }

    fn read_report_descriptor(&self, bus: &Controller) -> Result<Vec<u8>, I2cError> {
        bus.transfer(self.addr, &self.desc.report_desc_reg.to_le_bytes(), self.desc.report_desc_len as usize)
    }

    pub fn reconfigure(&mut self, bus: &Controller, mode: Mode) {
        let touchpad = Touchpad::from(&self.parsed);
        let mouse = Mouse::from(&self.parsed);
        if touchpad.is_some() && mode != Mode::Mouse {
            let ok = self.enable_touch_mode(bus);
            self.touch_mode_ok = Some(ok);
            if !ok {
                say!("przełączenie w tryb wielodotyku nie powiodło się");
            }
        }
        self.driver = match (touchpad, mouse, mode) {
            (Some(t), _, Mode::Touch) => Driver::Touchpad(t),
            (Some(t), None, Mode::Auto) => Driver::Touchpad(t),
            (Some(t), Some(_), Mode::Auto) if self.touch_mode_ok == Some(true) => Driver::Touchpad(t),
            (Some(t), Some(m), Mode::Auto) if t.report_id() != m.report_id() => Driver::Both(t, m),
            (_, Some(m), _) => Driver::Mouse(m),
            (Some(_), None, Mode::Mouse) => Driver::Ignored("tryb myszy wymuszony, a urządzenie nie ma kolekcji Mouse".into()),
            (None, None, _) => {
                let apps: Vec<String> = self.parsed.applications.iter().map(|&a| hid::usage_name(a)).collect();
                Driver::Ignored(alloc::format!("nieobsługiwane kolekcje: {}", apps.join(", ")))
            }
        };
        say!("{}", self.driver_summary());
    }

    /// Switches a precision touchpad from mouse emulation to multi-touch
    /// reports: Input Mode = 3, and both surface and button reporting on.
    fn enable_touch_mode(&self, bus: &Controller) -> bool {
        let is_feature = |f: &&hid::Field, usage| f.kind == Kind::Feature && f.is(hid::PAGE_DIGITIZER, usage);
        let Some(mode) = self.parsed.fields.iter().find(|f| is_feature(f, hid::USAGE_INPUT_MODE)) else {
            say!("brak raportu Input Mode: urządzenie zostaje w trybie, w jakim jest");
            return false;
        };
        let mut ok = self.write_feature(bus, mode.report_id, &[(hid::USAGE_INPUT_MODE, INPUT_MODE_TOUCHPAD)]);
        let selective = self
            .parsed
            .fields
            .iter()
            .find(|f| is_feature(f, hid::USAGE_SURFACE_SWITCH) || is_feature(f, hid::USAGE_BUTTON_SWITCH));
        if let Some(f) = selective {
            ok &= self.write_feature(bus, f.report_id, &[(hid::USAGE_SURFACE_SWITCH, 1), (hid::USAGE_BUTTON_SWITCH, 1)]);
        }
        ok
    }

    fn write_feature(&self, bus: &Controller, id: u8, values: &[(u16, u32)]) -> bool {
        let len = self.parsed.report_len(Kind::Feature, id).max(2);
        let mut buf = alloc::vec![0u8; len];
        buf[0] = id;
        for f in self.parsed.fields.iter().filter(|f| f.kind == Kind::Feature && f.report_id == id && f.page == hid::PAGE_DIGITIZER) {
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
        match self.set_feature(bus, id, &buf) {
            Ok(()) => true,
            Err(e) => {
                say!("SET_REPORT feature {id}: {}", e.describe());
                false
            }
        }
    }

    pub fn active(&self) -> bool {
        !matches!(self.driver, Driver::Ignored(_))
    }

    /// One input report without the length prefix, None when nothing new.
    pub fn read_input(&mut self, bus: &Controller) -> Option<Vec<u8>> {
        let b = match bus.transfer(self.addr, &[], self.desc.max_input as usize) {
            Ok(b) => b,
            Err(e) => {
                self.read_errors += 1;
                if self.read_errors.is_power_of_two() {
                    say!("odczyt raportu z 0x{:02x}: {} (błąd nr {})", self.addr, e.describe(), self.read_errors);
                }
                return None;
            }
        };
        let len = le16(&b, 0) as usize;
        if len <= 2 || len > b.len() {
            return None;
        }
        self.reports += 1;
        Some(b[2..len].to_vec())
    }

    pub fn handle(&mut self, report: &[u8]) {
        match &mut self.driver {
            Driver::Touchpad(t) => t.report(report),
            Driver::Mouse(m) => m.report(report),
            Driver::Both(t, m) => {
                t.report(report);
                m.report(report);
            }
            Driver::Ignored(_) => {}
        }
    }

    pub fn driver_summary(&self) -> String {
        match &self.driver {
            Driver::Touchpad(t) => t.describe(),
            Driver::Mouse(m) => m.describe(),
            Driver::Both(t, m) => alloc::format!("{}; {}", t.describe(), m.describe()),
            Driver::Ignored(why) => alloc::format!("pominięte: {why}"),
        }
    }

    pub fn describe(&self, bus: &Controller) -> String {
        let d = &self.desc;
        let mut out = String::new();
        let _ = writeln!(out, "{:04x}:{:04x} v{:04x} na {} adres 0x{:02x}", d.vendor, d.product, d.version, bus.name, self.addr);
        let _ = writeln!(
            out,
            "  rejestry: deskryptor {:#x}, raporty {:#x} ({} B), wejście {:#x} (max {} B), komendy {:#x}, dane {:#x}",
            d.reg, d.report_desc_reg, d.report_desc_len, d.input_reg, d.max_input, d.command_reg, d.data_reg
        );
        let mode = match self.touch_mode_ok {
            Some(true) => "ustawiony",
            Some(false) => "BŁĄD",
            None => "nie dotyczy",
        };
        let _ = writeln!(out, "  {}; tryb wielodotyku: {mode}", self.driver_summary());
        let _ = writeln!(out, "  raportów {}, błędów odczytu {}", self.reports, self.read_errors);
        out
    }
}
