//! DisplayPort AUX channel of the display engine: DPCD and EDID over
//! I2C-over-AUX. `ctl` is the channel's AUX_CH_CTL register (0x64010 +
//! 0x100 per DDI on Haswell and later, 0xE4110 + 0x100 per PCH port on
//! Sandy / Ivy Bridge).

use alloc::vec::Vec;

use display::dp::Aux;
use rt::hw::Mmio;
use rt::time;

const AUX_SEND_BUSY: u32 = 1 << 31;
const AUX_DONE: u32 = 1 << 30;
const AUX_TIME_OUT_ERROR: u32 = 1 << 28;
const AUX_TIME_OUT_MAX: u32 = 3 << 26;
const AUX_RECEIVE_ERROR: u32 = 1 << 25;
pub const DDI_AUX_CTL: usize = 0x64010;
pub const PCH_AUX_CTL: usize = 0xE4110;

pub struct IntelAux<'a> {
    pub mmio: &'a Mmio,
    pub ctl: usize,
}

impl IntelAux<'_> {
    fn ctl(&self) -> usize {
        self.ctl
    }

    /// One AUX transaction; returns the reply (first byte = reply code).
    fn xfer(&mut self, msg: &[u8], reply_max: usize) -> Option<Vec<u8>> {
        for _attempt in 0..5 {
            for _ in 0..100 {
                if self.mmio.read32(self.ctl()) & AUX_SEND_BUSY == 0 {
                    break;
                }
                time::sleep_ns(10_000);
            }
            for (i, chunk) in msg.chunks(4).enumerate() {
                let mut w = 0u32;
                for (j, b) in chunk.iter().enumerate() {
                    w |= (*b as u32) << (24 - 8 * j);
                }
                self.mmio.write32(self.ctl() + 4 + i * 4, w);
            }
            let ctl = AUX_SEND_BUSY
                | AUX_DONE
                | AUX_TIME_OUT_ERROR
                | AUX_TIME_OUT_MAX
                | AUX_RECEIVE_ERROR
                | (msg.len() as u32) << 20
                | (32 - 1) << 5 // fast wake sync pulses
                | (32 - 1); // sync pulses
            self.mmio.write32(self.ctl(), ctl);
            let mut st = 0;
            for _ in 0..200 {
                st = self.mmio.read32(self.ctl());
                if st & AUX_SEND_BUSY == 0 {
                    break;
                }
                time::sleep_ns(10_000);
            }
            self.mmio.write32(self.ctl(), st | AUX_DONE | AUX_TIME_OUT_ERROR | AUX_RECEIVE_ERROR);
            if st & AUX_SEND_BUSY != 0 || st & AUX_TIME_OUT_ERROR != 0 {
                return None; // nothing on the other end
            }
            if st & AUX_RECEIVE_ERROR != 0 {
                time::sleep_ns(500_000);
                continue;
            }
            let n = (((st >> 20) & 0x1F) as usize).min(20).min(reply_max + 1);
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let w = self.mmio.read32(self.ctl() + 4 + (i / 4) * 4);
                out.push((w >> (24 - 8 * (i % 4))) as u8);
            }
            // AUX_DEFER / I2C_DEFER: try again
            if out.first().is_some_and(|r| r & 0xF0 == 0x20 || r & 0x0F == 0x02) {
                time::sleep_ns(500_000);
                continue;
            }
            return Some(out);
        }
        None
    }
}

impl Aux for IntelAux<'_> {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool {
        for (i, chunk) in buf.chunks_mut(16).enumerate() {
            let a = addr + (i * 16) as u32;
            let msg = [0x90 | ((a >> 16) & 0xF) as u8, (a >> 8) as u8, a as u8, (chunk.len() - 1) as u8];
            match self.xfer(&msg, chunk.len()) {
                Some(r) if r.first() == Some(&0) && r.len() > chunk.len() => chunk.copy_from_slice(&r[1..=chunk.len()]),
                _ => return false,
            }
        }
        true
    }

    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        for (i, chunk) in data.chunks(16).enumerate() {
            let a = addr + (i * 16) as u32;
            let mut msg = Vec::from([0x80 | ((a >> 16) & 0xF) as u8, (a >> 8) as u8, a as u8, (chunk.len() - 1) as u8]);
            msg.extend_from_slice(chunk);
            if !matches!(self.xfer(&msg, 0), Some(r) if r.first() == Some(&0)) {
                return false;
            }
        }
        true
    }

    fn i2c_read(&mut self, dev: u8, offset: u8, buf: &mut [u8]) -> bool {
        // I2C-over-AUX: write the offset (MOT), then read with MOT, then stop
        let write = [0x40, 0, dev, 0, offset];
        if !matches!(self.xfer(&write, 0), Some(r) if r.first().is_some_and(|c| c & 0xF0 == 0)) {
            return false;
        }
        let read = [0x50, 0, dev, (buf.len() - 1) as u8];
        let ok = match self.xfer(&read, buf.len()) {
            Some(r) if r.first() == Some(&0) && r.len() > buf.len() => {
                buf.copy_from_slice(&r[1..=buf.len()]);
                true
            }
            _ => false,
        };
        let _ = self.xfer(&[0x10, 0, dev], 0); // address-only read without MOT: stop
        ok
    }
}
