//! Driver manager: starts a hardware driver only when the machine has a
//! device for it, so absent hardware costs neither a process nor memory.
//!
//! Rules come from /etc/sys/drivers.conf, one per line:
//!
//! ```text
//! # name        caps  devices
//! intel-gen7    dev   8086:01??/03 8086:04??/03
//! soundd        dev   *:*/0403
//! ```
//!
//! A device pattern is `vendor:device` in hex with `?` matching any digit
//! and `*` any ID, optionally followed by `/cc` or `/ccss` (PCI class and
//! subclass). `always` starts the driver unconditionally. The driver image
//! is /usr/lib/drivers/<name>; it gets the matched devices as `bb:ss.f`
//! arguments and only the listed caps.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::fs::{self, File, O_STAT};
use rt::hw::PciDev;
use rt::println;
use rt::proc::{CAP_BLK, CAP_DEV, CAP_FB, CAP_INPUT, CAP_POWER};

const CONFIG: &str = "/etc/sys/drivers.conf";
const DRIVER_DIR: &str = "/usr/lib/drivers";
const DEFAULT_CONFIG: &str = include_str!("../../../rootfs/etc/sys/drivers.conf");
/// How long to wait for the root file system.
const WAIT_FS_MS: u64 = 60_000;
const RETRY_MS: u64 = 100;

enum State {
    NoHardware,
    Running(usize, Vec<String>),
    Failed(String),
}

struct Entry {
    name: String,
    state: State,
}

#[derive(Default)]
pub struct Manager {
    next_try_ms: u64,
    done: bool,
    entries: Vec<Entry>,
}

struct Pattern {
    vendor: String,
    device: String,
    class: Option<String>,
}

fn digits_match(pattern: &str, value: &str) -> bool {
    pattern == "*" || pattern.len() == value.len() && pattern.chars().zip(value.chars()).all(|(p, v)| p == '?' || p == v)
}

impl Pattern {
    fn parse(s: &str) -> Option<Pattern> {
        let (ids, class) = match s.split_once('/') {
            Some((ids, class)) => (ids, Some(class.to_ascii_lowercase())),
            None => (s, None),
        };
        let (vendor, device) = ids.split_once(':')?;
        Some(Pattern { vendor: vendor.to_ascii_lowercase(), device: device.to_ascii_lowercase(), class })
    }

    fn matches(&self, d: &PciDev) -> bool {
        let class_ok = self.class.as_deref().is_none_or(|c| {
            let full = format!("{:02x}{:02x}", d.class, d.subclass);
            full.starts_with(c) && (c.len() == 2 || c.len() == 4)
        });
        class_ok && digits_match(&self.vendor, &format!("{:04x}", d.vendor)) && digits_match(&self.device, &format!("{:04x}", d.device))
    }
}

fn parse_caps(s: &str) -> u32 {
    s.split(',')
        .map(|c| match c {
            "fb" => CAP_FB,
            "input" => CAP_INPUT,
            "blk" => CAP_BLK,
            "power" => CAP_POWER,
            "dev" => CAP_DEV,
            _ => 0,
        })
        .fold(0, |a, b| a | b)
}

fn start(name: &str, caps: u32, devices: Vec<String>) -> State {
    let path = format!("{DRIVER_DIR}/{name}");
    let image = match fs::read(&path) {
        Ok(i) => i,
        Err(e) => return State::Failed(format!("brak {path} ({})", e.message())),
    };
    let mut args: Vec<&str> = alloc::vec![name];
    args.extend(devices.iter().map(String::as_str));
    match rt::proc::spawn_with_caps(&image, &args, &[], caps) {
        Ok(pid) => {
            println!("[sysd] sterownik {name} uruchomiony (pid {pid}) dla {}", devices.join(" "));
            State::Running(pid, devices)
        }
        Err(e) => State::Failed(format!("spawn: {}", e.message())),
    }
}

impl Manager {
    /// Called periodically until every driver is settled.
    pub fn tick(&mut self) {
        if self.done {
            return;
        }
        let now = rt::time::now_ms();
        if now < self.next_try_ms {
            return;
        }
        self.next_try_ms = now + RETRY_MS;
        if File::open(DRIVER_DIR, O_STAT).is_err() {
            if now >= WAIT_FS_MS {
                println!("[sysd] brak {DRIVER_DIR}: sterowniki sprzętowe nie zostaną uruchomione");
                self.done = true;
            }
            return;
        }
        self.done = true;
        let config = fs::read_to_string(CONFIG).unwrap_or_else(|_| String::from(DEFAULT_CONFIG));
        let pci = rt::hw::pci_devices();
        for line in config.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let mut words = line.split_whitespace();
            let (Some(name), Some(caps)) = (words.next(), words.next()) else { continue };
            if self.entries.iter().any(|e| e.name == name) {
                continue;
            }
            let patterns: Vec<&str> = words.collect();
            let always = patterns.contains(&"always");
            let parsed: Vec<Pattern> = patterns.iter().filter_map(|p| Pattern::parse(p)).collect();
            let devices: Vec<String> = pci.iter().filter(|d| parsed.iter().any(|p| p.matches(d))).map(PciDev::location).collect();
            let state = if devices.is_empty() && !always { State::NoHardware } else { start(name, parse_caps(caps), devices) };
            self.entries.push(Entry { name: String::from(name), state });
        }
    }

    /// The `sys:/drivers` report.
    pub fn status(&self) -> String {
        if !self.done {
            return String::from("czekam na system plików\n");
        }
        let alive: Vec<usize> = rt::dev::processes().iter().map(|p| p.pid as usize).collect();
        let mut s = String::new();
        for e in &self.entries {
            let state = match &e.state {
                State::NoHardware => String::from("nieuruchomiony (brak sprzętu)"),
                State::Running(pid, devs) if alive.contains(pid) => format!("działa, pid {pid}, {}", devs.join(" ")),
                State::Running(pid, devs) => format!("zakończył się (pid {pid}), {}", devs.join(" ")),
                State::Failed(why) => format!("błąd: {why}"),
            };
            s.push_str(&format!("{:<14} {state}\n", e.name));
        }
        s
    }
}
