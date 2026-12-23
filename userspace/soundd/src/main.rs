#![no_std]
#![no_main]

extern crate alloc;

mod codec;
mod hda;
mod mixer;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::fs::{Error, KIND_DIR, KIND_FILE, Result, Stat};
use rt::hw::{self, PciDev};
use rt::println;
use rt::scheme::{self, Handles, OP_CLOSE, OP_FSTAT, OP_FSYNC, OP_OPEN, OP_READ, OP_WRITE, Packet};
use rt::time::now_ms;

use codec::{Codec, Jack};
use hda::{BUFFER_BYTES, Controller, PERIOD_BYTES};
use mixer::{Stream, Volume};

rt::entry!(main);

/// `audio:` scheme
///   audio:pcm       write s16le stereo 48 kHz; blocks while the queue is full
///   audio:volume    0–100, read or write
///   audio:mute      0 or 1, read or write
///   audio:status    controller, codecs, output paths, streams
const LISTING: &str = "pcm\nvolume\nmute\nstatus\n";
const LEAD_BYTES: usize = PERIOD_BYTES * 3;
const ACTIVE_POLL_MS: u64 = 4;
const IDLE_POLL_MS: u64 = 500;
const JACK_POLL_MS: u64 = 700;
const CLASS_MULTIMEDIA: u8 = 0x04;
const SUBCLASS_HDA: u8 = 0x03;
const SUBCLASS_AUDIO: u8 = 0x01;
const INTEL: u16 = 0x8086;

enum Handle {
    Pcm(Stream),
    Text { name: &'static str, data: Vec<u8>, pos: usize },
}

struct Parked {
    request: u64,
    handle: usize,
    data: Vec<u8>,
}

struct Sound {
    hc: Controller,
    codecs: Vec<Codec>,
    handles: Handles<Handle>,
    parked: Vec<Parked>,
    volume: Volume,
    played: u64,
    filled: u64,
    last_position: usize,
    silent: bool,
    headphones: bool,
    jack_checked: u64,
    device: String,
}

fn reply(request: u64, result: Result<usize>, data: &[u8]) {
    let code = match result {
        Ok(n) => n as isize,
        Err(e) => e.code(),
    };
    scheme::reply(request, code, data);
}

fn stat_bytes(st: &Stat) -> &[u8] {
    unsafe { core::slice::from_raw_parts(st as *const Stat as *const u8, core::mem::size_of::<Stat>()) }
}

fn is_hda(d: &PciDev) -> bool {
    d.class == CLASS_MULTIMEDIA && (d.subclass == SUBCLASS_HDA || d.vendor == INTEL && d.subclass == SUBCLASS_AUDIO)
}

impl Sound {
    fn streams(&mut self) -> impl Iterator<Item = &mut Stream> {
        self.handles.iter_mut().filter_map(|h| match h {
            Handle::Pcm(s) => Some(s),
            _ => None,
        })
    }

    fn active(&mut self) -> bool {
        self.streams().any(|s| s.queued_samples() > 0) || !self.parked.is_empty()
    }

    fn advance_clock(&mut self) {
        let pos = self.hc.position();
        let delta = (pos + BUFFER_BYTES - self.last_position) % BUFFER_BYTES;
        self.last_position = pos;
        self.played += delta as u64;
        if self.played > self.filled {
            self.filled = self.played.next_multiple_of(PERIOD_BYTES as u64);
        }
    }

    fn write_period(&mut self, at: usize) -> bool {
        let mut chunk = vec![0u8; PERIOD_BYTES];
        let volume = self.volume;
        let any = mixer::mix(&mut chunk, self.streams(), volume);
        if let Some(ring) = self.hc.ring() {
            ring[at..at + PERIOD_BYTES].copy_from_slice(&chunk);
        }
        any
    }

    /// Keeps the hardware a few periods ahead of what it plays.
    fn refill(&mut self) {
        self.advance_clock();
        let mut produced = false;
        while self.filled < self.played + LEAD_BYTES as u64 {
            let at = (self.filled % BUFFER_BYTES as u64) as usize;
            produced |= self.write_period(at);
            self.filled += PERIOD_BYTES as u64;
        }
        if produced {
            self.silent = false;
        } else if !self.silent && !self.active() {
            if let Some(ring) = self.hc.ring() {
                ring.fill(0);
            }
            self.silent = true;
        }
        self.retry_parked();
    }

    fn retry_parked(&mut self) {
        let parked = core::mem::take(&mut self.parked);
        for mut p in parked {
            let taken = match self.handles.get(p.handle) {
                Ok(Handle::Pcm(s)) => s.push(&p.data),
                _ => {
                    reply(p.request, Err(Error::BadHandle), &[]);
                    continue;
                }
            };
            if taken > 0 {
                reply(p.request, Ok(taken), &[]);
            } else {
                p.data.shrink_to_fit();
                self.parked.push(p);
            }
        }
    }

    fn route_jacks(&mut self, now: u64) {
        if now < self.jack_checked + JACK_POLL_MS {
            return;
        }
        self.jack_checked = now;
        let mut plugged = false;
        for c in &self.codecs {
            for out in c.outputs.iter().filter(|o| o.jack == Jack::Headphone) {
                plugged |= c.plugged(&mut self.hc, out);
            }
        }
        if plugged == self.headphones {
            return;
        }
        self.headphones = plugged;
        for c in &self.codecs {
            for out in c.outputs.iter().filter(|o| o.jack == Jack::Speaker) {
                c.set_pin(&mut self.hc, out, !plugged);
            }
        }
    }

    fn status(&mut self) -> String {
        let streams = self.streams().count();
        let mut s = format!("urządzenie: {}\n{}\n", self.device, self.hc.summary());
        for c in &self.codecs {
            s.push_str(&c.describe());
        }
        s.push_str(&format!(
            "format: 48000 Hz, 16 bit, stereo\nstrumienie: {streams}\ngłośność: {}%{}\nsłuchawki: {}\n",
            self.volume.level,
            if self.volume.muted { " (wyciszone)" } else { "" },
            if self.headphones { "podłączone" } else { "brak" }
        ));
        s
    }

    fn text_of(&mut self, name: &'static str) -> Vec<u8> {
        match name {
            "volume" => format!("{}\n", self.volume.level).into_bytes(),
            "mute" => format!("{}\n", self.volume.muted as u8).into_bytes(),
            "status" => self.status().into_bytes(),
            _ => LISTING.as_bytes().to_vec(),
        }
    }

    fn open(&mut self, path: &str) -> Result<usize> {
        let name: &'static str = match path.trim_matches('/') {
            "pcm" => return Ok(self.handles.insert(Handle::Pcm(Stream::default()))),
            "volume" => "volume",
            "mute" => "mute",
            "status" => "status",
            "" => "",
            _ => return Err(Error::NotFound),
        };
        let data = self.text_of(name);
        Ok(self.handles.insert(Handle::Text { name, data, pos: 0 }))
    }

    fn set_control(&mut self, name: &str, data: &[u8]) -> Result<usize> {
        let value: u32 = core::str::from_utf8(data).map_err(|_| Error::Invalid)?.trim().parse().map_err(|_| Error::Invalid)?;
        match name {
            "volume" => self.volume.level = value.min(100) as u8,
            "mute" => self.volume.muted = value != 0,
            _ => return Err(Error::ReadOnly),
        }
        Ok(data.len())
    }

    fn handle(&mut self, pkt: &Packet, data: &[u8]) {
        let id = pkt.handle as usize;
        match pkt.op {
            OP_OPEN => {
                let result = core::str::from_utf8(data).map_err(|_| Error::Invalid).and_then(|p| self.open(p));
                reply(pkt.id, result, &[]);
            }
            OP_CLOSE => {
                self.parked.retain(|p| p.handle != id);
                let _ = self.handles.remove(id);
                if pkt.pid != 0 {
                    reply(pkt.id, Ok(0), &[]);
                }
            }
            OP_WRITE => match self.handles.get(id) {
                Ok(Handle::Pcm(stream)) => {
                    let taken = stream.push(data);
                    if taken == 0 && !data.is_empty() {
                        self.parked.push(Parked { request: pkt.id, handle: id, data: data.to_vec() });
                    } else {
                        reply(pkt.id, Ok(taken), &[]);
                    }
                    self.silent = false;
                }
                Ok(Handle::Text { name, .. }) => {
                    let name = *name;
                    let r = self.set_control(name, data);
                    reply(pkt.id, r, &[]);
                }
                Err(e) => reply(pkt.id, Err(e), &[]),
            },
            OP_READ => match self.handles.get(id) {
                Ok(Handle::Text { data: text, pos, .. }) => {
                    let start = (*pos).min(text.len());
                    let n = (pkt.len as usize).min(text.len() - start);
                    *pos += n;
                    let chunk = text[start..start + n].to_vec();
                    reply(pkt.id, Ok(n), &chunk);
                }
                Ok(Handle::Pcm(_)) => reply(pkt.id, Err(Error::Invalid), &[]),
                Err(e) => reply(pkt.id, Err(e), &[]),
            },
            OP_FSTAT => {
                let st = match self.handles.get(id) {
                    Ok(Handle::Text { name: "", .. }) => Stat { kind: KIND_DIR, mode: 0o555, nlink: 1, ..Stat::default() },
                    Ok(Handle::Text { data, .. }) => Stat { kind: KIND_FILE, mode: 0o666, size: data.len() as u64, nlink: 1, ..Stat::default() },
                    _ => Stat { kind: KIND_FILE, mode: 0o222, nlink: 1, ..Stat::default() },
                };
                reply(pkt.id, Ok(0), stat_bytes(&st));
            }
            OP_FSYNC => reply(pkt.id, Ok(0), &[]),
            _ => reply(pkt.id, Err(Error::NoSys), &[]),
        }
    }

    fn run(&mut self, scheme_id: u64) -> ! {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let now = now_ms();
            self.refill();
            self.route_jacks(now);
            let wait = if self.silent { IDLE_POLL_MS } else { ACTIVE_POLL_MS };
            let mut pkt = Packet::default();
            if scheme::recv_timeout(scheme_id, &mut pkt, &mut buf, wait * 1_000_000) >= 0 {
                let len = (pkt.len as usize).min(buf.len());
                let data = if matches!(pkt.op, OP_WRITE | OP_OPEN) { buf[..len].to_vec() } else { Vec::new() };
                self.handle(&pkt, &data);
                while scheme::recv(scheme_id, &mut pkt, &mut buf, true) >= 0 {
                    let len = (pkt.len as usize).min(buf.len());
                    let data = if matches!(pkt.op, OP_WRITE | OP_OPEN) { buf[..len].to_vec() } else { Vec::new() };
                    self.handle(&pkt, &data);
                }
            }
        }
    }
}

fn start(dev: &PciDev) -> Option<Sound> {
    let mut hc = Controller::open(dev)?;
    let mut codecs = Vec::new();
    let present = hc.codecs;
    for address in (0..15u8).filter(|a| present & (1 << a) != 0) {
        if let Some(c) = Codec::probe(&mut hc, address) {
            codecs.push(c);
        }
    }
    if codecs.iter().all(|c| c.outputs.is_empty()) {
        println!("[soundd] {:04x}:{:04x}: żaden kodek nie ma wyjścia audio", dev.vendor, dev.device);
        return None;
    }
    let tag = hc.stream_tag();
    for c in &codecs {
        c.enable(&mut hc, tag);
    }
    if !hc.start_output() {
        println!("[soundd] nie można uruchomić strumienia DMA");
        return None;
    }
    Some(Sound {
        hc,
        codecs,
        handles: Handles::default(),
        parked: Vec::new(),
        volume: Volume { level: 70, muted: false },
        played: 0,
        filled: 0,
        last_position: 0,
        silent: false,
        headphones: false,
        jack_checked: 0,
        device: format!("HDA {:04x}:{:04x} ({})", dev.vendor, dev.device, dev.location()),
    })
}

fn main() {
    let devices: Vec<PciDev> = hw::pci_devices().into_iter().filter(is_hda).collect();
    let Some(mut sound) = devices.iter().find_map(start) else {
        println!("[soundd] brak obsługiwanej karty dźwiękowej (Intel HDA)");
        return;
    };
    for c in &sound.codecs {
        for line in c.describe().lines() {
            println!("[soundd] {line}");
        }
    }
    let scheme_id = match scheme::create("audio") {
        Ok(id) => id,
        Err(e) => {
            println!("[soundd] nie można zarejestrować schematu audio: {}", e.message());
            return;
        }
    };
    sound.run(scheme_id)
}
