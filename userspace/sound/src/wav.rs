use alloc::vec::Vec;

use crate::{Error, Source};

const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;
const CHUNK_FRAMES: usize = 4096;

pub struct Wav {
    data: Vec<u8>,
    start: usize,
    end: usize,
    pos: usize,
    rate: u32,
    channels: usize,
    bits: u16,
    float: bool,
}

fn le16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn le32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn f32_to_i16(bits: u32) -> i16 {
    let v = f32::from_bits(bits);
    let scaled = if v.is_nan() { 0.0 } else { v * 32767.0 };
    if scaled >= 32767.0 {
        i16::MAX
    } else if scaled <= -32768.0 {
        i16::MIN
    } else {
        scaled as i16
    }
}

impl Wav {
    pub fn parse(data: Vec<u8>) -> Result<Wav, Error> {
        if data.get(0..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WAVE") {
            return Err(Error::Format);
        }
        let mut at = 12;
        let mut format = None;
        let mut body = None;
        while at + 8 <= data.len() {
            let id = &data[at..at + 4];
            let len = le32(&data, at + 4).ok_or(Error::Format)? as usize;
            let content = at + 8;
            match id {
                b"fmt " => format = Some(content),
                b"data" => body = Some((content, (content + len).min(data.len()))),
                _ => {}
            }
            at = content + len + (len & 1);
        }
        let (fmt, (start, end)) = (format.ok_or(Error::Format)?, body.ok_or(Error::Format)?);
        let mut tag = le16(&data, fmt).ok_or(Error::Format)?;
        if tag == EXTENSIBLE {
            tag = le16(&data, fmt + 24).ok_or(Error::Format)?;
        }
        let channels = le16(&data, fmt + 2).ok_or(Error::Format)? as usize;
        let rate = le32(&data, fmt + 4).ok_or(Error::Format)?;
        let bits = le16(&data, fmt + 14).ok_or(Error::Format)?;
        let float = tag == FLOAT;
        let supported = match tag {
            PCM => matches!(bits, 8 | 16 | 24 | 32),
            FLOAT => bits == 32,
            _ => false,
        };
        if !supported || channels == 0 || rate == 0 {
            return Err(Error::Unsupported);
        }
        Ok(Wav { data, start, end, pos: start, rate, channels, bits, float })
    }

    fn frame_bytes(&self) -> usize {
        self.channels * self.bits as usize / 8
    }

    fn sample(&self, at: usize) -> i16 {
        let d = &self.data;
        match (self.bits, self.float) {
            (8, _) => ((d[at] as i16) - 128) << 8,
            (16, _) => i16::from_le_bytes([d[at], d[at + 1]]),
            (24, _) => i16::from_le_bytes([d[at + 1], d[at + 2]]),
            (32, true) => f32_to_i16(u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])),
            _ => i16::from_le_bytes([d[at + 2], d[at + 3]]),
        }
    }
}

impl Source for Wav {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> usize {
        self.channels
    }

    fn total_frames(&self) -> Option<u64> {
        Some(((self.end - self.start) / self.frame_bytes()) as u64)
    }

    fn read(&mut self, out: &mut Vec<i16>) -> bool {
        let step = (self.bits / 8) as usize;
        let stop = (self.pos + CHUNK_FRAMES * self.frame_bytes()).min(self.end);
        let whole = stop - (stop - self.pos) % self.frame_bytes();
        while self.pos < whole {
            out.push(self.sample(self.pos));
            self.pos += step;
        }
        self.pos < self.end && whole > self.start
    }

    fn seek(&mut self, frame: u64) {
        self.pos = (self.start + frame as usize * self.frame_bytes()).min(self.end);
    }
}
