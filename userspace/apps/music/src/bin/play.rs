#![no_std]
#![no_main]

//! play: plays WAV and MP3 files from the terminal.

extern crate alloc;

use rt::{err, out};
use sound::{Output, Track};

rt::entry!(main);

const TICK_MS: u64 = 20;

fn clock(ms: u64) -> alloc::string::String {
    alloc::format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

fn play(path: &str, output: &mut Output) -> bool {
    let mut track = match Track::open(&rt::fs::absolute(path)) {
        Ok(t) => t,
        Err(e) => {
            err!("play: {path}: {}\n", e.message());
            return false;
        }
    };
    let total = track.duration_ms().map(clock).unwrap_or_default();
    let mut shown = u64::MAX;
    while output.pump(&mut track) {
        let second = track.position_ms() / 1000;
        if second != shown {
            shown = second;
            out!("\r{path}  {} / {total}  ", clock(track.position_ms()));
        }
        rt::time::sleep_ms(TICK_MS);
    }
    rt::time::sleep_ms(200);
    out!("\n");
    true
}

fn main() {
    let files = &rt::env::args()[1..];
    if files.is_empty() {
        err!("użycie: play <plik.wav|plik.mp3>...\n");
        rt::sys::exit(2);
    }
    let mut output = match Output::open() {
        Ok(o) => o,
        Err(e) => {
            err!("play: {}\n", e.message());
            rt::sys::exit(1)
        }
    };
    let ok = files.iter().fold(true, |ok, f| play(f, &mut output) && ok);
    rt::sys::exit(if ok { 0 } else { 1 })
}
