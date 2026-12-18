#![no_std]
#![no_main]

extern crate alloc;

mod drivers;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::dev::{self, POWER_OFF, POWER_REBOOT};
use rt::fs::{self, Error, File, KIND_CHAR, KIND_DIR, KIND_FILE, O_STAT, O_WRITE, Result, SEEK_CUR, SEEK_END, SEEK_SET, Stat};
use rt::println;
use rt::scheme::{Handles, Scheme, Server, caller, normalize};

rt::entry!(main);

const ENTRIES: [&str; 13] = ["version", "uptime", "memory", "proc", "devices", "usb", "drivers", "schemes", "power", "hostname", "null", "zero", "random"];
const HOSTNAME_FILE: &str = "/etc/hostname";
const DEFAULT_HOSTNAME: &str = "kosix";
const DEVICES: [&str; 3] = ["null", "zero", "random"];

struct Open {
    name: String,
    data: Vec<u8>,
    pos: usize,
    written: Vec<u8>,
    by_root: bool,
}

struct SysScheme {
    handles: Handles<Open>,
    /// None until read from /etc/hostname (the root file system may come later).
    hostname: Option<String>,
    seed: u64,
    drivers: drivers::Manager,
}

fn is_device(name: &str) -> bool {
    DEVICES.contains(&name)
}

fn sync_all() {
    for scheme in fs::schemes() {
        if scheme == "sys" {
            continue;
        }
        if let Ok(f) = File::open(&format!("{scheme}:/"), O_STAT) {
            let _ = f.sync();
        }
    }
}

fn duration(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

impl SysScheme {
    fn fill_random(&mut self, buf: &mut [u8]) {
        if self.seed == 0 {
            self.seed = rt::time::now_ns() ^ 0x9e37_79b9_7f4a_7c15;
        }
        for b in buf {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            *b = (self.seed >> 24) as u8;
        }
    }

    fn content(&mut self, name: &str) -> Result<Vec<u8>> {
        let text = match name {
            "" => {
                let mut s = String::new();
                for e in ENTRIES {
                    s.push_str(e);
                    s.push('\n');
                }
                s
            }
            "version" => String::from("KosixOS 0.1 (mikrojądro, x86_64)\n"),
            "uptime" => {
                let ms = rt::time::now_ms();
                format!("{} ({} ms)\n", duration(ms), ms)
            }
            "memory" => {
                let i = dev::sysinfo();
                format!("razem={}\nwolne={}\nzajete={}\n", i.mem_total, i.mem_free, i.mem_total.saturating_sub(i.mem_free))
            }
            "proc" => {
                let mut s = String::from("PID   PPID  UID   STAN     UPRAWNIENIA  NAZWA\n");
                for p in dev::processes() {
                    s.push_str(&format!("{:<5} {:<5} {:<5} {:<8} {:<12} {}\n", p.pid, p.parent, p.uid, p.state_name(), caps(p.caps), p.name()));
                }
                s
            }
            "devices" => {
                let mut s = String::new();
                for d in rt::hw::pci_devices() {
                    s.push_str(&format!("{:02x}:{:02x}.{} {:04x}:{:04x} {:02x}{:02x}{:02x} {}\n", d.bus, d.slot, d.func, d.vendor, d.device, d.class, d.subclass, d.prog_if, d.irq));
                }
                s
            }
            "usb" => {
                let mut s = String::new();
                for d in rt::hw::usb_devices() {
                    let ifaces: Vec<String> = d.interfaces().iter().map(|i| format!("{:02x}{:02x}{:02x}", i[0], i[1], i[2])).collect();
                    let driver = match d.driver() {
                        rt::hw::UsbDriver::None => "-",
                        rt::hw::UsbDriver::Hub => "hub",
                        rt::hw::UsbDriver::Hid => "hid",
                        rt::hw::UsbDriver::Storage => "storage",
                        rt::hw::UsbDriver::Net => "usbnet",
                        rt::hw::UsbDriver::Bluetooth => "btusb",
                    };
                    s.push_str(&format!("{:04x}:{:04x} {:02x}{:02x}{:02x} {} {} {}\n", d.vendor, d.product, d.class, d.subclass, d.protocol, d.speed_name().replace(' ', ""), driver, ifaces.join(",")));
                }
                s
            }
            "schemes" => {
                let mut s = String::new();
                for name in fs::schemes() {
                    s.push_str(&name);
                    s.push('\n');
                }
                s
            }
            "drivers" => self.drivers.status(),
            "power" => String::from("poweroff\nreboot\n"),
            "hostname" => format!("{}\n", self.hostname()),
            _ => return Err(Error::NotFound),
        };
        Ok(text.into_bytes())
    }

    fn hostname(&mut self) -> String {
        if self.hostname.is_none() {
            self.hostname = fs::read_to_string(HOSTNAME_FILE).ok().map(|t| String::from(t.trim())).filter(|t| !t.is_empty());
        }
        self.hostname.clone().unwrap_or_else(|| String::from(DEFAULT_HOSTNAME))
    }

    fn commit(&mut self, name: &str, data: &[u8], by_root: bool) -> Result<()> {
        let text = core::str::from_utf8(data).map_err(|_| Error::Invalid)?.trim();
        match name {
            "power" => {
                let op = match text {
                    "poweroff" | "shutdown" | "off" => POWER_OFF,
                    "reboot" | "restart" => POWER_REBOOT,
                    _ => return Err(Error::Invalid),
                };
                println!("[sysd] {}: synchronizacja dysków", text);
                sync_all();
                let r = dev::power(op);
                Err(Error::from_code(r.min(-1)))
            }
            "hostname" => {
                if !by_root {
                    return Err(Error::Denied);
                }
                if text.is_empty() || text.len() > 63 {
                    return Err(Error::Invalid);
                }
                self.hostname = Some(String::from(text));
                fs::write(HOSTNAME_FILE, format!("{text}\n").as_bytes())
            }
            _ => Err(Error::ReadOnly),
        }
    }
}

fn caps(mask: u64) -> String {
    let names = ["fb", "input", "blk", "power", "dev"];
    let list: Vec<&str> = names.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, n)| *n).collect();
    if list.is_empty() { String::from("-") } else { list.join(",") }
}

impl Scheme for SysScheme {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        let path = normalize(path);
        let name = String::from(path.trim_start_matches('/'));
        if flags & O_WRITE != 0 && !matches!(name.as_str(), "power" | "hostname") && !is_device(&name) {
            return Err(Error::ReadOnly);
        }
        let data = if flags & O_STAT != 0 || is_device(&name) { Vec::new() } else { self.content(&name)? };
        if flags & O_STAT != 0 && !name.is_empty() && !ENTRIES.contains(&name.as_str()) {
            return Err(Error::NotFound);
        }
        Ok(self.handles.insert(Open { name, data, pos: 0, written: Vec::new(), by_root: caller().1.is_root() }))
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        match h.name.as_str() {
            "null" => return Ok(0),
            "zero" => {
                buf.fill(0);
                return Ok(buf.len());
            }
            "random" => {
                self.fill_random(buf);
                return Ok(buf.len());
            }
            _ => {}
        }
        let start = h.pos.min(h.data.len());
        let n = buf.len().min(h.data.len() - start);
        buf[..n].copy_from_slice(&h.data[start..start + n]);
        h.pos += n;
        Ok(n)
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        if is_device(&h.name) {
            return Ok(data.len());
        }
        h.written.extend_from_slice(data);
        let (name, written, by_root) = (h.name.clone(), h.written.clone(), h.by_root);
        if written.contains(&b'\n') || name == "power" {
            self.handles.get(id)?.written.clear();
            self.commit(&name, &written, by_root)?;
        }
        Ok(data.len())
    }

    fn seek(&mut self, id: usize, offset: i64, whence: usize) -> Result<u64> {
        let h = self.handles.get(id)?;
        let base = match whence {
            SEEK_SET => 0,
            SEEK_CUR => h.pos as i64,
            SEEK_END => h.data.len() as i64,
            _ => return Err(Error::Invalid),
        };
        let target = base.checked_add(offset).filter(|t| *t >= 0).ok_or(Error::Invalid)?;
        h.pos = target as usize;
        Ok(target as u64)
    }

    fn close(&mut self, id: usize) -> Result<()> {
        let h = self.handles.remove(id)?;
        if !h.written.is_empty() {
            self.commit(&h.name, &h.written, h.by_root)?;
        }
        Ok(())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let h = self.handles.get(id)?;
        if is_device(&h.name) {
            return Ok(Stat { kind: KIND_CHAR, mode: 0o666, nlink: 1, ..Stat::default() });
        }
        let kind = if h.name.is_empty() { KIND_DIR } else { KIND_FILE };
        let (name, cached) = (h.name.clone(), h.data.len());
        let size = if cached == 0 { self.content(&name).map(|d| d.len()).unwrap_or(0) } else { cached };
        Ok(Stat { kind, mode: 0o644, size: size as u64, nlink: 1, ..Stat::default() })
    }
}

fn main() {
    let mut server = Server::default();
    if let Err(e) = server.register("sys") {
        println!("[sysd] nie można utworzyć schematu sys: {}", e.message());
        return;
    }
    let mut sys = SysScheme { handles: Handles::default(), hostname: None, seed: 0, drivers: drivers::Manager::default() };
    loop {
        server.serve_within(&mut [("sys", &mut sys)], 50);
        sys.drivers.tick();
    }
}
