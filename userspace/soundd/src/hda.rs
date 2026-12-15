//! Intel High Definition Audio controller: reset, the CORB/RIRB command
//! rings (with the immediate command interface as a fallback) and one
//! output stream that loops over a ring of DMA periods.

use rt::hw::{Dma, Mmio, PciDev};
use rt::time::{now_ms, sleep_ms};

const GCAP: usize = 0x00;
const GCTL: usize = 0x08;
const STATESTS: usize = 0x0E;
const INTCTL: usize = 0x20;
const CORBLBASE: usize = 0x40;
const CORBUBASE: usize = 0x44;
const CORBWP: usize = 0x48;
const CORBRP: usize = 0x4A;
const CORBCTL: usize = 0x4C;
const CORBSIZE: usize = 0x4E;
const RIRBLBASE: usize = 0x50;
const RIRBUBASE: usize = 0x54;
const RIRBWP: usize = 0x58;
const RINTCNT: usize = 0x5A;
const RIRBCTL: usize = 0x5C;
const RIRBSTS: usize = 0x5D;
const RIRBSIZE: usize = 0x5E;
const ICOI: usize = 0x60;
const ICII: usize = 0x64;
const ICIS: usize = 0x68;
const STREAMS: usize = 0x80;
const STREAM_STRIDE: usize = 0x20;

const SD_CTL: usize = 0x00;
const SD_STS: usize = 0x03;
const SD_LPIB: usize = 0x04;
const SD_CBL: usize = 0x08;
const SD_LVI: usize = 0x0C;
const SD_FMT: usize = 0x12;
const SD_BDPL: usize = 0x18;
const SD_BDPU: usize = 0x1C;

const CTL_RESET: u8 = 1;
const CTL_RUN: u8 = 2;
const DMA_RUN: u8 = 2;
/// Without it the controller never flags "responses ready" and stops
/// taking commands after RINTCNT answers.
const RESPONSE_IRQ: u8 = 1;
const RESET_POINTER: u16 = 0x8000;
const ICIS_BUSY: u16 = 1;
const ICIS_VALID: u16 = 2;
const TIMEOUT_MS: u64 = 50;

/// 48 kHz, 16 bits, two channels.
pub const FORMAT_48K_S16_STEREO: u16 = 0x0011;
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
pub const FRAME_BYTES: usize = 4;
pub const PERIOD_FRAMES: usize = 512;
pub const PERIODS: usize = 8;
pub const PERIOD_BYTES: usize = PERIOD_FRAMES * FRAME_BYTES;
pub const BUFFER_BYTES: usize = PERIOD_BYTES * PERIODS;

const STREAM_TAG: u8 = 1;
const PCI_TCSEL: u8 = 0x44;

fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    let deadline = now_ms() + TIMEOUT_MS;
    while now_ms() < deadline {
        if done() {
            return true;
        }
        rt::time::sleep_ns(20_000);
    }
    done()
}

enum Commands {
    Rings { corb: Dma, rirb: Dma, entries: u16, rirb_read: u16 },
    Immediate,
}

pub struct Controller {
    mmio: Mmio,
    commands: Commands,
    pub codecs: u16,
    output_streams: usize,
    input_streams: usize,
    buffer: Option<Dma>,
    bdl: Option<Dma>,
}

fn ring_entries(size_reg: u8) -> (u8, u16) {
    if size_reg & 0x40 != 0 {
        (2, 256)
    } else if size_reg & 0x20 != 0 {
        (1, 16)
    } else {
        (0, 2)
    }
}

impl Controller {
    pub fn open(dev: &PciDev) -> Option<Controller> {
        dev.enable(true, false, true);
        if dev.vendor == 0x8086
            && let Some(v) = dev.read(PCI_TCSEL)
        {
            dev.write(PCI_TCSEL, v & !0x07);
        }
        let mmio = dev.map(0)?;
        let gcap = mmio.read16(GCAP);
        let mut c = Controller {
            mmio,
            commands: Commands::Immediate,
            codecs: 0,
            output_streams: ((gcap >> 12) & 0xF) as usize,
            input_streams: ((gcap >> 8) & 0xF) as usize,
            buffer: None,
            bdl: None,
        };
        if c.output_streams == 0 || !c.reset() {
            return None;
        }
        c.codecs = c.mmio.read16(STATESTS) & 0x7FFF;
        c.mmio.write16(STATESTS, 0x7FFF);
        c.mmio.write32(INTCTL, 0);
        if let Some(rings) = c.start_rings() {
            c.commands = rings;
        }
        Some(c)
    }

    fn reset(&mut self) -> bool {
        self.mmio.write8(CORBCTL, 0);
        self.mmio.write8(RIRBCTL, 0);
        let gctl = self.mmio.read32(GCTL);
        self.mmio.write32(GCTL, gctl & !1);
        if !wait_until(|| self.mmio.read32(GCTL) & 1 == 0) {
            return false;
        }
        sleep_ms(1);
        self.mmio.write32(GCTL, self.mmio.read32(GCTL) | 1);
        if !wait_until(|| self.mmio.read32(GCTL) & 1 == 1) {
            return false;
        }
        sleep_ms(2);
        true
    }

    fn start_rings(&mut self) -> Option<Commands> {
        let m = &self.mmio;
        let corb = Dma::alloc(4096)?;
        let rirb = Dma::alloc(4096)?;
        let (corb_sel, entries) = ring_entries(m.read8(CORBSIZE));
        let (rirb_sel, _) = ring_entries(m.read8(RIRBSIZE));
        m.write32(CORBLBASE, corb.phys as u32);
        m.write32(CORBUBASE, (corb.phys >> 32) as u32);
        m.write8(CORBSIZE, (m.read8(CORBSIZE) & !3) | corb_sel);
        m.write16(CORBRP, RESET_POINTER);
        wait_until(|| m.read16(CORBRP) & RESET_POINTER != 0);
        m.write16(CORBRP, 0);
        if !wait_until(|| m.read16(CORBRP) & RESET_POINTER == 0) {
            return None;
        }
        m.write16(CORBWP, 0);
        m.write32(RIRBLBASE, rirb.phys as u32);
        m.write32(RIRBUBASE, (rirb.phys >> 32) as u32);
        m.write8(RIRBSIZE, (m.read8(RIRBSIZE) & !3) | rirb_sel);
        m.write16(RIRBWP, RESET_POINTER);
        m.write16(RINTCNT, 1);
        m.write8(RIRBSTS, 0x05);
        m.write8(CORBCTL, DMA_RUN);
        m.write8(RIRBCTL, DMA_RUN | RESPONSE_IRQ);
        Some(Commands::Rings { corb, rirb, entries, rirb_read: 0 })
    }

    /// Sends one verb and returns the codec's answer.
    pub fn command(&mut self, codec: u8, node: u8, verb: u32) -> Option<u32> {
        let word = (codec as u32) << 28 | (node as u32) << 20 | (verb & 0xF_FFFF);
        let answer = match &mut self.commands {
            Commands::Rings { corb, rirb, entries, rirb_read } => {
                let m = &self.mmio;
                let wp = (m.read16(CORBWP) & 0xFF).wrapping_add(1) % *entries;
                corb.write32(wp as usize * 4, word);
                m.write16(CORBWP, wp);
                let expected = (*rirb_read + 1) % *entries;
                let ok = wait_until(|| m.read16(RIRBWP) & 0xFF == expected);
                m.write8(RIRBSTS, 0x05);
                if ok {
                    *rirb_read = expected;
                    Some(rirb.read32(expected as usize * 8))
                } else {
                    *rirb_read = m.read16(RIRBWP) & 0xFF;
                    None
                }
            }
            Commands::Immediate => self.immediate(word),
        };
        if answer.is_none() && matches!(self.commands, Commands::Rings { .. }) {
            rt::println!("[soundd] brak odpowiedzi z pierścieni CORB/RIRB, przechodzę na polecenia bezpośrednie");
            self.mmio.write8(CORBCTL, 0);
            self.mmio.write8(RIRBCTL, 0);
            self.commands = Commands::Immediate;
            return self.immediate(word);
        }
        answer
    }

    fn immediate(&self, word: u32) -> Option<u32> {
        let m = &self.mmio;
        if !wait_until(|| m.read16(ICIS) & ICIS_BUSY == 0) {
            return None;
        }
        m.write32(ICOI, word);
        m.write16(ICIS, ICIS_VALID | ICIS_BUSY);
        wait_until(|| m.read16(ICIS) & ICIS_VALID != 0).then(|| m.read32(ICII))
    }

    fn stream_base(&self) -> usize {
        STREAMS + self.input_streams * STREAM_STRIDE
    }

    pub fn stream_tag(&self) -> u8 {
        STREAM_TAG
    }

    /// Prepares the first output stream with a looping ring of periods.
    pub fn start_output(&mut self) -> bool {
        let (Some(buffer), Some(bdl)) = (Dma::alloc(BUFFER_BYTES), Dma::alloc(4096)) else { return false };
        for i in 0..PERIODS {
            let at = i * 16;
            bdl.write64(at, buffer.phys + (i * PERIOD_BYTES) as u64);
            bdl.write32(at + 8, PERIOD_BYTES as u32);
            bdl.write32(at + 12, 0);
        }
        let base = self.stream_base();
        let m = &self.mmio;
        m.write8(base + SD_CTL, 0);
        m.write8(base + SD_CTL, CTL_RESET);
        wait_until(|| m.read8(base + SD_CTL) & CTL_RESET != 0);
        m.write8(base + SD_CTL, 0);
        if !wait_until(|| m.read8(base + SD_CTL) & CTL_RESET == 0) {
            return false;
        }
        m.write32(base + SD_BDPL, bdl.phys as u32);
        m.write32(base + SD_BDPU, (bdl.phys >> 32) as u32);
        m.write32(base + SD_CBL, BUFFER_BYTES as u32);
        m.write16(base + SD_LVI, (PERIODS - 1) as u16);
        m.write16(base + SD_FMT, FORMAT_48K_S16_STEREO);
        m.write8(base + SD_STS, 0x1C);
        let tag = (STREAM_TAG as u32) << 20;
        m.write32(base + SD_CTL, (m.read32(base + SD_CTL) & !(0xF << 20)) | tag);
        m.write32(base + SD_CTL, m.read32(base + SD_CTL) | CTL_RUN as u32);
        self.buffer = Some(buffer);
        self.bdl = Some(bdl);
        true
    }

    /// Byte offset in the ring the hardware is playing now.
    pub fn position(&self) -> usize {
        self.mmio.read32(self.stream_base() + SD_LPIB) as usize % BUFFER_BYTES
    }

    pub fn ring(&mut self) -> Option<&mut [u8]> {
        self.buffer.as_mut().map(|b| &mut b.as_mut_slice()[..BUFFER_BYTES])
    }

    pub fn summary(&self) -> alloc::string::String {
        let mode = match self.commands {
            Commands::Rings { .. } => "CORB/RIRB",
            Commands::Immediate => "bezpośrednie",
        };
        alloc::format!("strumienie wyjściowe {}, wejściowe {}, polecenia {mode}", self.output_streams, self.input_streams)
    }
}
