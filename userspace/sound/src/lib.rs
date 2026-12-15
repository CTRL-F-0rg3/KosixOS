#![no_std]

//! Playing sound on KosixOS: decoders (WAV, MP3), conversion to the
//! system format (48 kHz, 16 bit, stereo) and output to `audio:pcm`.

extern crate alloc;

pub mod mp3;
pub mod output;
pub mod resample;
pub mod track;
pub mod wav;

pub use output::{Output, mute, set_mute, set_volume, volume};
pub use track::Track;

/// Sample rate of `audio:pcm`.
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Io,
    Format,
    Unsupported,
    NoDevice,
}

impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Error::Io => "nie można odczytać pliku",
            Error::Format => "nieznany format pliku",
            Error::Unsupported => "nieobsługiwany wariant formatu",
            Error::NoDevice => "brak urządzenia audio (audio:pcm)",
        }
    }
}

/// A decoder producing interleaved 16-bit samples at its own rate.
pub trait Source {
    fn rate(&self) -> u32;
    fn channels(&self) -> usize;
    fn total_frames(&self) -> Option<u64>;
    /// Appends the next chunk; false at the end of the stream.
    fn read(&mut self, out: &mut alloc::vec::Vec<i16>) -> bool;
    fn seek(&mut self, frame: u64);
}

pub const AUDIO_EXTENSIONS: [&str; 4] = ["wav", "mp3", "mp2", "mp1"];

pub fn is_audio(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| AUDIO_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}
