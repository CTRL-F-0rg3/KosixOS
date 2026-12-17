//! Finds candidate I2C slave addresses in the firmware's ACPI tables.
//!
//! There is no AML interpreter yet, so instead of evaluating _CRS this scans
//! DSDT and SSDTs for I2cSerialBusV2 resource descriptors (they are stored
//! verbatim inside Buffer objects) and collects their slave addresses.
//! Whether a HID-over-I2C device (PNP0C50 / ACPI0C50) is declared at all is
//! reported too. The caller then probes the addresses for a HID descriptor.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

pub struct I2cResource {
    pub addr: u16,
    pub speed_hz: u32,
    /// Controller the device hangs off, e.g. `\_SB.PC00.I2C1`.
    pub source: String,
}

pub struct Hints {
    pub resources: Vec<I2cResource>,
    pub declares_hid: bool,
    pub tables: usize,
    /// _HID/_CID values of input devices and serial IO controllers
    pub input_ids: Vec<String>,
}

impl Hints {
    pub fn addresses(&self) -> Vec<u16> {
        let mut out: Vec<u16> = Vec::new();
        for r in &self.resources {
            if !out.contains(&r.addr) {
                out.push(r.addr);
            }
        }
        out
    }

    pub fn describe(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "tabel DSDT/SSDT: {}, HID-over-I2C (PNP0C50) zadeklarowane: {}",
            self.tables,
            if self.declares_hid { "tak" } else { "nie" }
        );
        for r in &self.resources {
            let _ = writeln!(out, "  0x{:02x} @ {} kHz  {}", r.addr, r.speed_hz / 1000, r.source);
        }
        if self.resources.is_empty() {
            out.push_str("  brak deskryptorów I2cSerialBus\n");
        }
        let _ = writeln!(out, "identyfikatory urządzeń wejścia: {}", if self.input_ids.is_empty() { String::from("brak") } else { self.input_ids.join(" ") });
        out
    }
}

fn tables() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if let Some(t) = rt::hw::acpi_table(b"DSDT", 0) {
        out.push(t);
    }
    for i in 0..64 {
        match rt::hw::acpi_table(b"SSDT", i) {
            Some(t) => out.push(t),
            None => break,
        }
    }
    out
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn resource_source(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let name = &bytes[..end];
    if name.iter().all(|b| b.is_ascii_graphic()) { String::from_utf8_lossy(name).into_owned() } else { String::from("?") }
}

/// I2cSerialBusV2 at `t[i..]`: 0 tag 0x8E, 1-2 length, 3 revision,
/// 4 source index, 5 bus type (1 = I2C), 6 flags, 7-8 type flags, 9 type
/// revision, 10-11 type data length, 12-15 speed, 16-17 slave address,
/// vendor data, then the resource source name.
fn parse_resource(t: &[u8], i: usize) -> Option<I2cResource> {
    if t[i] != 0x8E || t[i + 5] != 1 {
        return None;
    }
    let len = u16::from_le_bytes([t[i + 1], t[i + 2]]) as usize;
    let type_len = u16::from_le_bytes([t[i + 10], t[i + 11]]) as usize;
    let speed_hz = u32::from_le_bytes([t[i + 12], t[i + 13], t[i + 14], t[i + 15]]);
    let addr = u16::from_le_bytes([t[i + 16], t[i + 17]]);
    let plausible = (12..=200).contains(&len) && type_len >= 6 && (10_000..=3_400_000).contains(&speed_hz) && (0x08..0x78).contains(&addr);
    if !plausible {
        return None;
    }
    let end = (i + 3 + len).min(t.len());
    let source = t.get(i + 12 + type_len..end).map(resource_source).unwrap_or_default();
    Some(I2cResource { addr, speed_hz, source })
}

/// Compressed EISA id (as stored after a DWord prefix) to text, e.g. PNP0F13.
fn eisa_id(b: &[u8]) -> Option<String> {
    let v = u16::from_be_bytes([b[0], b[1]]);
    if v & 0x8000 != 0 {
        return None;
    }
    let letter = |n: u16| (1..=26).contains(&n).then(|| (b'@' + n as u8) as char);
    let mut out = String::new();
    out.push(letter((v >> 10) & 0x1F)?);
    out.push(letter((v >> 5) & 0x1F)?);
    out.push(letter(v & 0x1F)?);
    let _ = write!(out, "{:02X}{:02X}", b[2], b[3]);
    Some(out)
}

const INTERESTING: [&str; 16] =
    ["PNP0F", "PNP03", "PNP0C50", "ACPI0C50", "SYN", "ELAN", "ALP", "ETD", "FTE", "GDIX", "MSFT", "TOS", "DLL", "PIXA", "INT34", "INTC10"];

/// Values that follow `_HID` or `_CID`: a string or an EISA id.
fn device_ids(t: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..t.len().saturating_sub(10) {
        let name = &t[i..i + 4];
        if name != b"_HID" && name != b"_CID" {
            continue;
        }
        let id = match t[i + 4] {
            0x0C => eisa_id(&t[i + 5..i + 9]),
            0x0D => {
                let rest = &t[i + 5..];
                rest.iter().take(16).position(|&b| b == 0).map(|end| String::from_utf8_lossy(&rest[..end]).into_owned())
            }
            _ => None,
        };
        if let Some(id) = id {
            out.push(id);
        }
    }
    out
}

pub fn scan() -> Hints {
    let all = tables();
    let mut hints = Hints { resources: Vec::new(), declares_hid: false, tables: all.len(), input_ids: Vec::new() };
    for t in all {
        // _HID as string, or EISA id PNP0C50 = 41 D0 0C 50 after a DWord prefix
        if contains(&t, b"PNP0C50") || contains(&t, b"ACPI0C50") || contains(&t, &[0x0C, 0x41, 0xD0, 0x0C, 0x50]) {
            hints.declares_hid = true;
        }
        for id in device_ids(&t) {
            if INTERESTING.iter().any(|p| id.starts_with(p)) && !hints.input_ids.contains(&id) {
                hints.input_ids.push(id);
            }
        }
        let mut i = 36;
        while i + 18 <= t.len() {
            if let Some(r) = parse_resource(&t, i) {
                let duplicate = hints.resources.iter().any(|o| o.addr == r.addr && o.source == r.source);
                if !duplicate {
                    hints.resources.push(r);
                }
            }
            i += 1;
        }
    }
    hints
}

/// DesignWare I2C controllers the firmware describes only in ACPI (AMD FCH,
/// Intel LPSS switched to ACPI mode): `_HID` and the Memory32Fixed range
/// from the `_CRS` that follows it (only its base is used, the core fits
/// in one page).
const DW_ACPI_IDS: [&str; 9] = ["AMDI0010", "AMDI0019", "AMDI0510", "AMD0010", "INT33C2", "INT33C3", "INT3432", "INT3433", "80860F41"];

pub struct AcpiController {
    pub id: String,
    pub base: u64,
}

pub fn dw_controllers() -> Vec<AcpiController> {
    let mut out: Vec<AcpiController> = Vec::new();
    for t in tables() {
        for i in 0..t.len().saturating_sub(16) {
            if &t[i..i + 4] != b"_HID" || t[i + 4] != 0x0D {
                continue;
            }
            let rest = &t[i + 5..];
            let Some(end) = rest.iter().take(16).position(|&b| b == 0) else { continue };
            let id = String::from_utf8_lossy(&rest[..end]).into_owned();
            if !DW_ACPI_IDS.contains(&id.as_str()) {
                continue;
            }
            let window = &t[i + 5 + end..(i + 1024).min(t.len())];
            let stop = window.windows(4).position(|w| w == b"_HID").unwrap_or(window.len());
            // Memory32Fixed: 86 09 00 <rw> <base u32> <length u32>
            let found = window[..stop].windows(12).find(|w| w[0] == 0x86 && w[1] == 0x09 && w[2] == 0x00 && w[3] <= 1);
            if let Some(w) = found {
                let base = u32::from_le_bytes([w[4], w[5], w[6], w[7]]) as u64;
                if base != 0 && !out.iter().any(|c| c.base == base) {
                    out.push(AcpiController { id, base });
                }
            }
        }
    }
    out
}
