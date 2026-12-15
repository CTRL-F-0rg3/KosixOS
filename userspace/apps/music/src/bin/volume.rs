#![no_std]
#![no_main]

//! volume: shows or sets the master volume.

extern crate alloc;

use rt::{err, out};

rt::entry!(main);

const HELP: &str = "\
volume              bieżąca głośność
volume <0-100>      ustawia głośność
volume +5 | -5      zmienia o podaną wartość
volume mute|unmute  wycisza albo przywraca dźwięk
";

fn main() {
    let Some(current) = sound::volume() else {
        err!("volume: brak serwera dźwięku (audio:)\n");
        rt::sys::exit(1)
    };
    let arg = rt::env::args().get(1).map(|s| s.as_str());
    let ok = match arg {
        None => {
            out!("{current}%{}\n", if sound::mute() { " (wyciszone)" } else { "" });
            true
        }
        Some("mute") => sound::set_mute(true),
        Some("unmute") => sound::set_mute(false),
        Some(v) if v.starts_with('+') || v.starts_with('-') => v.parse::<i32>().is_ok_and(|d| sound::set_volume((current as i32 + d).clamp(0, 100) as u32)),
        Some(v) => v.parse::<u32>().is_ok_and(sound::set_volume),
    };
    if !ok {
        err!("{HELP}");
        rt::sys::exit(2);
    }
}
