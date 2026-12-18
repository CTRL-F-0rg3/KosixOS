#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use rt::fs::{Error, KIND_CHAR, KIND_FILE, Result, Stat};
use rt::hw;
use rt::println;
use rt::scheme::{self, Handles, Scheme, Server};

rt::entry!(main);

const PIT_HZ: u32 = 1_193_182;
const PIT_CMD: u16 = 0x43;
const PIT_CH2: u16 = 0x42;
const PORT_B: u16 = 0x61;

const MIN_HZ: u32 = 20;
const MAX_HZ: u32 = 20_000;
const MAX_MS: u64 = 5_000;
const LOG_CAP: usize = 64;
const GROUP_WHEEL: u32 = 10;

fn tone_on(hz: u32) {
    let hz = hz.clamp(MIN_HZ, MAX_HZ);
    let div = (PIT_HZ / hz).clamp(1, u16::MAX as u32) as u16;
    hw::outb(PIT_CMD, 0xB6);
    hw::outb(PIT_CH2, (div & 0xFF) as u8);
    hw::outb(PIT_CH2, (div >> 8) as u8);
    hw::outb(PORT_B, hw::inb(PORT_B) | 0x03);
}

fn tone_off() {
    hw::outb(PORT_B, hw::inb(PORT_B) & !0x03);
}

/// "440 200" -> Some((440 Hz, 200 ms)), "off" -> None
fn parse(data: &[u8]) -> Result<Option<(u32, u64)>> {
    let text = core::str::from_utf8(data).map_err(|_| Error::Invalid)?;
    let mut words = text.split_whitespace();
    let first = words.next().ok_or(Error::Invalid)?;
    if first == "off" {
        if words.next().is_some() {
            return Err(Error::Invalid);
        }
        return Ok(None);
    }
    let hz: u32 = first.parse().map_err(|_| Error::Invalid)?;
    let ms: u64 = words
        .next()
        .ok_or(Error::Invalid)?
        .parse()
        .map_err(|_| Error::Invalid)?;
    if words.next().is_some() || !(MIN_HZ..=MAX_HZ).contains(&hz) || ms == 0 {
        return Err(Error::Invalid);
    }
    Ok(Some((hz, ms.min(MAX_MS))))
}

use alloc::collections::BTreeMap;

enum HandleKind {
    Tone,
    Snapshot,
}

struct Beeper {
    handles: Handles<HandleKind>,
    snapshots: BTreeMap<usize, Vec<u8>>,
    active_handles: usize,
    off_at: Option<u64>,
    current_hz: Option<u32>,
    total_tones: u64,
    log: VecDeque<String>,
}
impl Beeper {
    fn new() -> Self {
        Self {
            handles: Handles::default(),
            off_at: None,
            current_hz: None,
            total_tones: 0,
            log: VecDeque::with_capacity(LOG_CAP),
        }
    }

    fn push_log(&mut self, msg: String) {
        if self.log.len() == LOG_CAP {
            self.log.pop_front();
        }
        self.log.push_back(msg);
    }

    fn stop_tone(&mut self, reason: &str) {
        if self.current_hz.is_some() || self.off_at.is_some() {
            tone_off();
            self.current_hz = None;
            self.off_at = None;
            self.push_log(format!("stop ({reason})"));
        }
    }

    fn status_bytes(&self) -> Vec<u8> {
        let state = match self.current_hz {
            Some(hz) => format!("stan: aktywny ({hz} Hz)\n"),
            None => String::from("stan: cisza\n"),
        };
        let mut out = state;
        out.push_str(&format!("łączna_liczba_tonów: {}\n", self.total_tones));
        out.push_str(&format!("aktywne_uchwyty: {}\n", self.handles.len()));
        out.into_bytes()
    }

    fn log_bytes(&self) -> Vec<u8> {
        let mut out = String::new();
        for line in &self.log {
            out.push_str(line);
            out.push('\n');
        }
        out.into_bytes()
    }

    fn can_control() -> bool {
        let (_pid, cred) = scheme::caller();
        if cred.uid == 0 || cred.gid == 0 {
            return true;
        }
        let n = (cred.ngroups as usize).min(cred.groups.len());
        cred.groups[..n].contains(&GROUP_WHEEL)
    }
}

impl Scheme for Beeper {
    fn open(&mut self, path: &str, _flags: usize, _pid: usize) -> Result<usize> {
        match path.trim_matches('/') {
            "tone" => {
                if !Self::can_control() {
                    return Err(Error::Perm);
                }
                Ok(self.handles.insert(HandleKind::Tone))
            }
            "status" => Ok(self.handles.insert(HandleKind::Snapshot(self.status_bytes()))),
            "log" => Ok(self.handles.insert(HandleKind::Snapshot(self.log_bytes()))),
            _ => Err(Error::NotFound),
        }
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let handle = self.handles.get_mut(id)?;
        match handle {
            HandleKind::Tone => Err(Error::Invalid),
            HandleKind::Snapshot(data) => {
                let n = buf.len().min(data.len());
                buf[..n].copy_from_slice(&data[..n]);
                data.drain(..n);
                Ok(n)
            }
        }
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        match self.handles.get(id)? {
            HandleKind::Tone => {}
            HandleKind::Snapshot(_) => return Err(Error::Perm),
        }

        match parse(data)? {
            Some((hz, ms)) => {
                tone_on(hz);
                self.current_hz = Some(hz);
                self.off_at = Some(rt::time::now_ms().saturating_add(ms));
                self.total_tones = self.total_tones.saturating_add(1);
                self.push_log(format!("ton {hz} Hz przez {ms} ms"));
            }
            None => {
                self.stop_tone("off");
            }
        }
        Ok(data.len())
    }

    fn close(&mut self, id: usize) -> Result<()> {
        let removed = self.handles.remove(id)?;
        if matches!(removed, HandleKind::Tone) {
            let still_open = self.handles.iter_mut().any(|h| matches!(h, HandleKind::Tone));
            if !still_open {
                self.stop_tone("close");
            }
        }
        Ok(())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let mode = match self.handles.get(id)? {
            HandleKind::Tone => 0o220,
            HandleKind::Snapshot(_) => 0o444,
        };
        Ok(Stat {
            kind: KIND_CHAR.max(KIND_FILE),
            mode,
            nlink: 1,
            ..Stat::default()
        })
    }
}

fn main() {
    let mut server = Server::default();
    server.register("beep").expect("schemat beep jest zajęty");
    let mut beeper = Beeper::new();
    tone_off();
    beeper.push_log(String::from("inicjalizacja"));
    println!("[pcspkr] gotowy: beep:tone, beep:status, beep:log");

    loop {
        let now = rt::time::now_ms();
        if let Some(t) = beeper.off_at {
            if now >= t {
                beeper.stop_tone("koniec czasu");
            }
        }

        let wait = match beeper.off_at {
            Some(t) => t.saturating_sub(rt::time::now_ms()).max(1),
            None => 1000,
        };
        server.serve_within(&mut [("beep", &mut beeper)], wait);
    }
}