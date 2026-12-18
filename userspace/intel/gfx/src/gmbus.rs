//! GMBUS: the display engine's I2C master, here for reading EDID from the
//! DDC pins of HDMI, DVI and VGA connectors. `base` is the register block
//! (0xC5100 on PCH platforms, 0x185100 on Valley View / Cherry View).

use alloc::vec::Vec;

use display::dp;
use rt::hw::Mmio;
use rt::time;

pub const BASE_PCH: usize = 0xC5100;
pub const BASE_VLV: usize = 0x18_5100;

const GMBUS0: usize = 0;
const GMBUS1: usize = 4;
const GMBUS2: usize = 8;
const GMBUS3: usize = 0xC;
const GMBUS_SW_RDY: u32 = 1 << 30;
const GMBUS_CYCLE_WAIT: u32 = 1 << 25;
const GMBUS_CYCLE_INDEX: u32 = 1 << 26;
const GMBUS_CYCLE_STOP: u32 = 4 << 25;
const GMBUS_SW_CLR_INT: u32 = 1 << 31;
const GMBUS_HW_RDY: u32 = 1 << 11;
const GMBUS_SATOER: u32 = 1 << 10;
const GMBUS_HW_WAIT_PHASE: u32 = 1 << 14;
const GMBUS_ACTIVE: u32 = 1 << 9;

fn wait(mmio: &Mmio, base: usize, bit: u32) -> Result<(), ()> {
    for _ in 0..500 {
        let st = mmio.read32(base + GMBUS2);
        if st & GMBUS_SATOER != 0 {
            return Err(());
        }
        if st & bit != 0 {
            return Ok(());
        }
        time::sleep_ns(20_000);
    }
    Err(())
}

fn reset(mmio: &Mmio, base: usize) {
    mmio.write32(base + GMBUS1, GMBUS_SW_CLR_INT);
    mmio.write32(base + GMBUS1, 0);
    mmio.write32(base + GMBUS0, 0);
}

/// Reads `len` bytes from DDC address `addr` starting at `offset`.
pub fn read(mmio: &Mmio, base: usize, pin: u32, addr: u8, offset: u8, len: usize) -> Option<Vec<u8>> {
    reset(mmio, base);
    mmio.write32(base + GMBUS0, pin); // 100 kHz
    mmio.write32(
        base + GMBUS1,
        GMBUS_SW_RDY | GMBUS_CYCLE_INDEX | GMBUS_CYCLE_WAIT | (len as u32) << 16 | (offset as u32) << 8 | (addr as u32) << 1 | 1,
    );
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        if wait(mmio, base, GMBUS_HW_RDY).is_err() {
            reset(mmio, base);
            return None;
        }
        let v = mmio.read32(base + GMBUS3);
        for i in 0..4 {
            if out.len() < len {
                out.push((v >> (8 * i)) as u8);
            }
        }
    }
    let _ = wait(mmio, base, GMBUS_HW_WAIT_PHASE);
    mmio.write32(base + GMBUS1, GMBUS_SW_RDY | GMBUS_CYCLE_STOP);
    for _ in 0..100 {
        if mmio.read32(base + GMBUS2) & GMBUS_ACTIVE == 0 {
            break;
        }
        time::sleep_ns(10_000);
    }
    mmio.write32(base + GMBUS0, 0);
    Some(out)
}

pub fn edid(mmio: &Mmio, base: usize, pin: u32) -> Option<Vec<u8>> {
    let mut data = read(mmio, base, pin, dp::DDC_EDID, 0, 128)?;
    if data.len() < 128 || data[0..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        return None;
    }
    if data[126] >= 1
        && let Some(ext) = read(mmio, base, pin, dp::DDC_EDID, 128, 128)
    {
        data.extend_from_slice(&ext);
    }
    Some(data)
}
