use alloc::vec::Vec;

use rt::fs::File;
use rt::time::now_ms;

use crate::{Error, RATE, Track};

const PCM: &str = "audio:pcm";
const VOLUME: &str = "audio:volume";
const MUTE: &str = "audio:mute";
/// How far ahead of the speakers the player stays.
const AHEAD_MS: u64 = 150;
const O_WRONLY: usize = 1;

/// A stream to the sound server, paced by the clock so that `pump`
/// never blocks a UI thread.
pub struct Output {
    file: File,
    started: u64,
    written: u64,
    paused_at: Option<u64>,
}

impl Output {
    pub fn open() -> Result<Output, Error> {
        let file = File::open(PCM, O_WRONLY).map_err(|_| Error::NoDevice)?;
        Ok(Output { file, started: now_ms(), written: 0, paused_at: None })
    }

    fn played_frames(&self, now: u64) -> u64 {
        let elapsed = self.paused_at.unwrap_or(now).saturating_sub(self.started);
        elapsed * RATE as u64 / 1000
    }

    /// Feeds `track` until the queue reaches `AHEAD_MS`; false at its end.
    pub fn pump(&mut self, track: &mut Track) -> bool {
        if self.paused_at.is_some() {
            return true;
        }
        let now = now_ms();
        let played = self.played_frames(now);
        if self.written < played {
            self.started = now - self.written * 1000 / RATE as u64;
        }
        let target = self.played_frames(now) + AHEAD_MS * RATE as u64 / 1000;
        if self.written >= target {
            return !track.finished();
        }
        let mut samples = Vec::new();
        let frames = track.take((target - self.written) as usize, &mut samples);
        self.write(&samples);
        self.written += frames as u64;
        !track.finished()
    }

    /// Writes stereo samples, blocking until the server took all of them.
    pub fn write(&mut self, samples: &[i16]) {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let _ = self.file.write_all(&bytes);
    }

    pub fn pause(&mut self) {
        self.paused_at.get_or_insert(now_ms());
    }

    pub fn resume(&mut self) {
        if let Some(at) = self.paused_at.take() {
            self.started += now_ms() - at;
        }
    }

    pub fn paused(&self) -> bool {
        self.paused_at.is_some()
    }

    /// Restarts the clock after a seek: what is queued plays out first.
    pub fn restart(&mut self) {
        self.started = now_ms();
        self.written = 0;
    }
}

fn read_number(path: &str) -> Option<u32> {
    rt::fs::read_to_string(path).ok()?.trim().parse().ok()
}

pub fn volume() -> Option<u32> {
    read_number(VOLUME)
}

pub fn set_volume(level: u32) -> bool {
    rt::fs::write(VOLUME, alloc::format!("{}", level.min(100)).as_bytes()).is_ok()
}

pub fn mute() -> bool {
    read_number(MUTE).is_some_and(|m| m != 0)
}

pub fn set_mute(on: bool) -> bool {
    rt::fs::write(MUTE, if on { b"1" } else { b"0" }).is_ok()
}
