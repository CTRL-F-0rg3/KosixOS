use alloc::vec::Vec;

use nanomp3::{DecodeError, Decoder, MAX_SAMPLES_PER_FRAME};

use crate::{Error, Source};

const WINDOW: usize = 16 * 1024;
/// Frames decoded and dropped before a seek target, so the bit reservoir
/// is filled again.
const SEEK_PREROLL: usize = 2;

struct Frame {
    offset: usize,
    first_sample: u64,
}

pub struct Mp3 {
    data: Vec<u8>,
    frames: Vec<Frame>,
    next: usize,
    decoder: Decoder,
    rate: u32,
    channels: usize,
    total: u64,
    pcm: Vec<i16>,
    drop_until: u64,
}

impl Mp3 {
    pub fn parse(data: Vec<u8>) -> Result<Mp3, Error> {
        let mut frames = Vec::new();
        let mut samples = 0u64;
        let (mut rate, mut channels) = (0, 0);
        for f in nanomp3::frames(&data) {
            if rate == 0 {
                rate = f.sample_rate;
                channels = f.channels.num() as usize;
            }
            frames.push(Frame { offset: f.offset, first_sample: samples });
            samples += f.samples as u64;
        }
        if frames.is_empty() || rate == 0 {
            return Err(Error::Format);
        }
        Ok(Mp3 { data, frames, next: 0, decoder: Decoder::new(), rate, channels, total: samples, pcm: alloc::vec![0; MAX_SAMPLES_PER_FRAME], drop_until: 0 })
    }
}

impl Source for Mp3 {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> usize {
        self.channels
    }

    fn total_frames(&self) -> Option<u64> {
        Some(self.total)
    }

    fn read(&mut self, out: &mut Vec<i16>) -> bool {
        let Some(frame) = self.frames.get(self.next) else { return false };
        let first = frame.first_sample;
        let start = frame.offset;
        let window = &self.data[start..(start + WINDOW).min(self.data.len())];
        self.next += 1;
        let produced = match self.decoder.decode(window, &mut self.pcm) {
            (_, Ok(info)) if info.channels.num() as usize == self.channels => info.samples_produced * self.channels,
            (_, Ok(info)) => return self.convert_channels(info.samples_produced, info.channels.num() as usize, out),
            (_, Err(DecodeError::NoFrame)) => return false,
            (_, Err(_)) => 0,
        };
        let skip = (self.drop_until.saturating_sub(first) as usize * self.channels).min(produced);
        out.extend_from_slice(&self.pcm[skip..produced]);
        true
    }

    fn seek(&mut self, frame: u64) {
        let index = self.frames.partition_point(|f| f.first_sample <= frame).saturating_sub(1);
        self.next = index.saturating_sub(SEEK_PREROLL);
        self.decoder = Decoder::new();
        self.drop_until = frame;
    }
}

impl Mp3 {
    /// Streams that switch between mono and stereo keep the channel count
    /// of their first frame.
    fn convert_channels(&mut self, samples: usize, from: usize, out: &mut Vec<i16>) -> bool {
        for i in 0..samples {
            let (l, r) = if from == 1 { (self.pcm[i], self.pcm[i]) } else { (self.pcm[2 * i], self.pcm[2 * i + 1]) };
            if self.channels == 1 {
                out.push(((l as i32 + r as i32) / 2) as i16);
            } else {
                out.extend_from_slice(&[l, r]);
            }
        }
        true
    }
}
