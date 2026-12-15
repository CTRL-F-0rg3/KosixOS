use alloc::collections::VecDeque;

use crate::hda::{CHANNELS, RATE};

/// A quarter of a second per stream: enough to ride out scheduling
/// hiccups, short enough that pause and volume changes feel immediate.
pub const QUEUE_SAMPLES: usize = RATE as usize * CHANNELS / 4;

#[derive(Default)]
pub struct Stream {
    queue: VecDeque<i16>,
    pending: Option<u8>,
}

impl Stream {
    pub fn queued_samples(&self) -> usize {
        self.queue.len()
    }

    /// Takes as much of `data` (s16le stereo) as fits; returns bytes taken.
    pub fn push(&mut self, data: &[u8]) -> usize {
        let mut taken = 0;
        let mut bytes = data.iter().copied();
        if let Some(low) = self.pending.take() {
            let Some(high) = bytes.next() else {
                self.pending = Some(low);
                return 0;
            };
            self.queue.push_back(i16::from_le_bytes([low, high]));
            taken += 1;
        }
        while self.queue.len() < QUEUE_SAMPLES {
            match (bytes.next(), bytes.next()) {
                (Some(low), Some(high)) => {
                    self.queue.push_back(i16::from_le_bytes([low, high]));
                    taken += 2;
                }
                (Some(low), None) => {
                    self.pending = Some(low);
                    taken += 1;
                    break;
                }
                _ => break,
            }
        }
        taken
    }

    fn pop(&mut self) -> Option<i16> {
        self.queue.pop_front()
    }
}

/// Software master volume: 0–100 mapped onto a square curve, which
/// sounds even to the ear.
#[derive(Clone, Copy)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}

impl Volume {
    fn gain(self) -> i32 {
        if self.muted { 0 } else { (self.level as i32).pow(2) * 65536 / 10_000 }
    }
}

/// Sums every stream into `out` (s16le stereo), applying the volume.
pub fn mix<'a>(out: &mut [u8], streams: impl Iterator<Item = &'a mut Stream>, volume: Volume) -> bool {
    let mut acc = alloc::vec![0i32; out.len() / 2];
    let mut any = false;
    for stream in streams {
        for slot in acc.iter_mut() {
            match stream.pop() {
                Some(s) => {
                    *slot += s as i32;
                    any = true;
                }
                None => break,
            }
        }
    }
    let gain = volume.gain() as i64;
    for (i, slot) in acc.iter().enumerate() {
        let v = ((*slot as i64 * gain) >> 16).clamp(i16::MIN as i64, i16::MAX as i64) as i16;
        out[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    any
}
