use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use crate::mp3::Mp3;
use crate::resample::Resampler;
use crate::wav::Wav;
use crate::{Error, RATE, Source};

/// A file being played: decoded on demand into the system format.
pub struct Track {
    source: Box<dyn Source>,
    resampler: Resampler,
    ready: VecDeque<i16>,
    scratch: Vec<i16>,
    position: u64,
    finished: bool,
}

pub fn open_source(data: Vec<u8>) -> Result<Box<dyn Source>, Error> {
    if data.starts_with(b"RIFF") {
        return Ok(Box::new(Wav::parse(data)?));
    }
    Ok(Box::new(Mp3::parse(data)?))
}

impl Track {
    pub fn open(path: &str) -> Result<Track, Error> {
        let data = rt::fs::read(path).map_err(|_| Error::Io)?;
        Ok(Track::from_source(open_source(data)?))
    }

    pub fn from_source(source: Box<dyn Source>) -> Track {
        Track { resampler: Resampler::new(source.rate()), source, ready: VecDeque::new(), scratch: Vec::new(), position: 0, finished: false }
    }

    pub fn duration_ms(&self) -> Option<u64> {
        self.source.total_frames().map(|f| f * 1000 / self.source.rate() as u64)
    }

    /// Milliseconds handed out so far (not what is audible yet).
    pub fn position_ms(&self) -> u64 {
        self.position * 1000 / RATE as u64
    }

    pub fn finished(&self) -> bool {
        self.finished && self.ready.is_empty()
    }

    pub fn seek_ms(&mut self, ms: u64) {
        let frame = ms * self.source.rate() as u64 / 1000;
        self.source.seek(frame);
        self.resampler.reset();
        self.ready.clear();
        self.position = ms * RATE as u64 / 1000;
        self.finished = false;
    }

    /// Appends up to `frames` stereo frames to `out`; fewer at the end.
    pub fn take(&mut self, frames: usize, out: &mut Vec<i16>) -> usize {
        while self.ready.len() < frames * 2 && !self.finished {
            self.scratch.clear();
            if !self.source.read(&mut self.scratch) {
                self.finished = true;
            }
            let mut converted = Vec::new();
            self.resampler.process(&self.scratch, self.source.channels(), &mut converted);
            self.ready.extend(converted);
        }
        let n = (frames * 2).min(self.ready.len()) / 2;
        out.extend(self.ready.drain(..n * 2));
        self.position += n as u64;
        n
    }
}
