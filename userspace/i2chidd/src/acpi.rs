//! Finds candidate I2C slave addresses in the firmware's ACPI tables.
//!
//! There is no AML interpreter yet, so instead of evaluating _CRS this scans
//! DSDT and SSDTs for I2cSerialBusV2 resource descriptors (they are stored
//! verbatim inside Buffer objects) and collects their slave addresses.
//! Whether a HID-over-I2C device (PNP0C50 / ACPI0C50) is declared at all is
//! reported too. The caller then probes the addresses for a HID descriptor.

use alloc::vec::Vec;

pub struct Hints {
    pub addresses: Vec<u16>,
    pub declares_hid: bool,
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

pub fn scan() -> Hints {
    let mut hints = Hints { addresses: Vec::new(), declares_hid: false };
    for t in tables() {
        if contains(&t, b"PNP0C50") || contains(&t, b"ACPI0C50") {
            hints.declares_hid = true;
        }
        // EISA-id encoded _HID/_CID: PNP0C50 = 0x41D0 0x0C50 -> 41 D0 0C 50
        if contains(&t, &[0x0C, 0x41, 0xD0, 0x0C, 0x50]) {
            hints.declares_hid = true;
        }
        let mut i = 36;
        while i + 18 <= t.len() {
            // Large resource 0x8E (GenericSerialBus), serial bus type 1 = I2C
            if t[i] == 0x8E && t[i + 5] == 1 {
                let len = u16::from_le_bytes([t[i + 1], t[i + 2]]) as usize;
                // 3 revision, 4 source index, 5 bus type, 6 flags, 7-8 type
                // flags, 9 type revision, 10-11 type data length,
                // 12-15 connection speed, 16-17 slave address
                let type_len = u16::from_le_bytes([t[i + 10], t[i + 11]]) as usize;
                let speed = u32::from_le_bytes([t[i + 12], t[i + 13], t[i + 14], t[i + 15]]);
                let addr = u16::from_le_bytes([t[i + 16], t[i + 17]]);
                let plausible = (12..=200).contains(&len)
                    && type_len >= 6
                    && (10_000..=3_400_000).contains(&speed)
                    && (0x08..0x78).contains(&addr);
                if plausible && !hints.addresses.contains(&addr) {
                    hints.addresses.push(addr);
                }
            }
            i += 1;
        }
    }
    hints
}
