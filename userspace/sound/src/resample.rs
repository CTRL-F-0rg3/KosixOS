use alloc::vec::Vec;

use crate::RATE;

/// Converts any channel count to stereo and any rate to 48 kHz with
/// linear interpolation in 32.32 fixed point.
pub struct Resampler {
    step: u64,
    phase: u64,
    previous: (i16, i16),
}

fn stereo(frame: &[i16]) -> (i16, i16) {
    match frame.len() {
        0 => (0, 0),
        1 => (frame[0], frame[0]),
        _ => (frame[0], frame[1]),
    }
}

fn lerp(a: i16, b: i16, t: u64) -> i16 {
    let t = (t >> 16) as i64;
    ((a as i64 * (65536 - t) + b as i64 * t) >> 16) as i16
}

impl Resampler {
    pub fn new(rate: u32) -> Resampler {
        Resampler { step: ((rate as u64) << 32) / RATE as u64, phase: 0, previous: (0, 0) }
    }

    pub fn reset(&mut self) {
        self.phase = 0;
        self.previous = (0, 0);
    }

    /// Consumes `input` (interleaved, `channels` per frame) and appends
    /// stereo 48 kHz frames to `out`.
    pub fn process(&mut self, input: &[i16], channels: usize, out: &mut Vec<i16>) {
        let frames: Vec<(i16, i16)> = input.chunks_exact(channels.max(1)).map(stereo).collect();
        if self.step == 1 << 32 {
            for (l, r) in &frames {
                out.extend_from_slice(&[*l, *r]);
            }
            self.previous = frames.last().copied().unwrap_or(self.previous);
            return;
        }
        let at = |i: usize| if i == 0 { self.previous } else { frames[i - 1] };
        let total = frames.len() as u64;
        while (self.phase >> 32) < total {
            let i = (self.phase >> 32) as usize;
            let t = self.phase & 0xFFFF_FFFF;
            let (a, b) = (at(i), frames[i]);
            out.extend_from_slice(&[lerp(a.0, b.0, t), lerp(a.1, b.1, t)]);
            self.phase += self.step;
        }
        self.phase -= total << 32;
        self.previous = frames.last().copied().unwrap_or(self.previous);
    }
}
