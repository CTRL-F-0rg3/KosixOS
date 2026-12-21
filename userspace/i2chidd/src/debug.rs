//! The `i2c:` scheme: read-only text files with the driver's state and
//! logs, and `ctl`, which takes debug commands (one per write). Files are
//! snapshots taken at open. `ctl` and `scan` touch the hardware and need
//! root or the wheel group.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use rt::fs::{Error, KIND_DIR, KIND_FILE, O_WRITE, Result, Stat};
use rt::scheme::Scheme;

use crate::device::{Device, Mode, Probe};
use crate::dw::Speed;
use crate::trace::{self, rings};
use crate::{Daemon, detail, device, say};

const WHEEL: u32 = 10;

const FILES: [&str; 14] = ["status", "log", "buses", "pci", "lspci", "acpi", "devices", "hid", "scan", "raw", "frames", "events", "result", "ctl"];

pub struct Handle {
    data: Vec<u8>,
    pos: usize,
    ctl: bool,
    dir: bool,
}

const HELP: &str = "\
rescan                     szukaj urządzeń od nowa
reset                      reset HID wszystkich urządzeń i ponowna konfiguracja
mode auto|touch|mouse      wymuś tryb (działa od następnego rescan)
speed fw|<kHz> [<MHz>]     prędkość SCL na wszystkich magistralach (opcjonalnie zegar wejściowy)
pause | resume             wstrzymaj / wznów odpytywanie urządzeń
probe <bus> <adres>        sprawdź jeden adres i podłącz, jeśli to HID
read <bus> <adres> <rej> <n>   zapis 2-bajtowego rejestru, odczyt n bajtów
recv <bus> <adres> <n>     sam odczyt n bajtów
send <bus> <adres> <bajty...>  sam zapis
gesture left|right|up|down  wyślij gest trzech palców (test kompozytora)
(adresy, rejestry i bajty szesnastkowo, bus/n/kHz/MHz dziesiętnie)
";

fn privileged() -> bool {
    let (_, cred) = rt::scheme::caller();
    cred.is_root() || cred.in_group(WHEEL)
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

fn dec(s: &str) -> Option<u32> {
    s.parse().ok()
}

impl Daemon {
    fn status(&self) -> String {
        let mut out = String::new();
        let active = self.devices.iter().filter(|d| d.active()).count();
        let _ = writeln!(
            out,
            "kontrolerów I2C: {}, urządzeń HID: {}, obsługiwanych: {active}, tryb: {:?}{}",
            self.buses.len(),
            self.devices.len(),
            self.mode,
            if self.paused { ", WSTRZYMANY" } else { "" }
        );
        let ago = rt::time::now_ms().saturating_sub(self.last_search) / 1000;
        let _ = writeln!(out, "wyszukiwań: {}, ostatnie {ago} s temu; ACPI: {} adresów", self.searches, self.hints.addresses().len());
        out.push_str(&self.search_report);
        for (i, d) in self.devices.iter().enumerate() {
            let _ = write!(out, "d{i}: {}", d.describe(&self.buses[d.bus]));
        }
        let r = rings();
        let _ = writeln!(out, "raportów: {}, ramek dotyku: {}, zdarzeń: {}", r.raw.count(), r.frames.count(), r.events.count());
        if self.buses.is_empty() {
            out.push_str("! brak kontrolera I2C: gładzik może być na PS/2 (`touchpad ps2`), kontroler ukryty w BIOS-ie\n  albo na innym hoście; zobacz `touchpad lspci` i `touchpad acpi`\n");
        } else if self.devices.is_empty() {
            out.push_str("! nic nie znaleziono: `touchpad scan` pokaże wszystkie adresy, które odpowiadają\n");
        } else if active > 0 && r.raw.count() == 0 {
            out.push_str("! urządzenie podłączone, ale nie przysłało raportu: dotknij gładzika i `touchpad raw`\n");
        }
        out
    }

    fn buses_text(&self) -> String {
        let mut out = String::new();
        for (i, b) in self.buses.iter().enumerate() {
            let _ = write!(out, "{i}: {}", b.describe());
        }
        if out.is_empty() {
            out.push_str("brak kontrolerów DesignWare I2C\n");
        }
        out
    }

    fn devices_text(&self) -> String {
        let mut out = String::new();
        for (i, d) in self.devices.iter().enumerate() {
            let _ = write!(out, "d{i}: {}", d.describe(&self.buses[d.bus]));
        }
        if out.is_empty() {
            out.push_str("brak urządzeń\n");
        }
        out
    }

    fn hid_text(&self) -> String {
        let mut out = String::new();
        for (i, d) in self.devices.iter().enumerate() {
            let _ = writeln!(out, "== d{i} {:04x}:{:04x}, deskryptor raportów {} B", d.desc.vendor, d.desc.product, d.report_desc.len());
            out.push_str(&d.parsed.describe());
            for chunk in d.report_desc.chunks(24) {
                let _ = writeln!(out, "  {}", trace::hex(chunk));
            }
        }
        if out.is_empty() {
            out.push_str("brak urządzeń\n");
        }
        out
    }

    fn scan_text(&self) -> String {
        let mut out = String::new();
        for (i, b) in self.buses.iter().enumerate() {
            let found: Vec<String> = b.scan().iter().map(|a| alloc::format!("{a:02x}")).collect();
            let list = if found.is_empty() { String::from("(nic)") } else { found.join(" ") };
            let _ = writeln!(out, "{i} {}: {list}", b.name);
        }
        if out.is_empty() {
            out.push_str("brak kontrolerów\n");
        }
        out
    }

    fn content(&self, name: &str) -> Option<String> {
        let r = rings();
        Some(match name {
            "status" => self.status(),
            "log" => r.log.text(),
            "buses" => self.buses_text(),
            "pci" => crate::dw::describe_pci(),
            "lspci" => crate::dw::lspci(),
            "acpi" => self.hints.describe(),
            "devices" => self.devices_text(),
            "hid" => self.hid_text(),
            "scan" => self.scan_text(),
            "raw" => r.raw.dump(),
            "frames" => r.frames.dump(),
            "events" => r.events.dump(),
            "result" => self.result.clone(),
            "ctl" => String::from(HELP),
            _ => return None,
        })
    }

    fn bus_addr(&self, bus: Option<&&str>, addr: Option<&&str>) -> core::result::Result<(usize, u16), String> {
        let bus = bus.and_then(|s| dec(s)).map(|b| b as usize).filter(|&b| b < self.buses.len());
        let addr = addr.and_then(|s| hex(s)).filter(|&a| (0x03..0x78).contains(&a));
        match (bus, addr) {
            (Some(b), Some(a)) => Ok((b, a as u16)),
            (None, _) => Err(alloc::format!("zły numer magistrali (0..{})", self.buses.len())),
            (_, None) => Err(String::from("zły adres (0x03..0x77)")),
        }
    }

    fn transfer_result(&self, bus: usize, addr: u16, wr: &[u8], len: usize) -> String {
        match self.buses[bus].transfer(addr, wr, len.min(1024)) {
            Ok(b) if b.is_empty() => String::from("ok"),
            Ok(b) => b.chunks(16).map(trace::hex).collect::<Vec<_>>().join("\n"),
            Err(e) => alloc::format!("błąd: {}", e.describe()),
        }
    }

    fn command(&mut self, line: &str) -> String {
        let words: Vec<&str> = line.split_whitespace().collect();
        let arg = |i: usize, parse: fn(&str) -> Option<u32>| words.get(i).and_then(|s| parse(s));
        match words.as_slice() {
            ["gesture", dir] => {
                let code = match *dir {
                    "left" => rt::dev::GESTURE_SWIPE_LEFT,
                    "right" => rt::dev::GESTURE_SWIPE_RIGHT,
                    "up" => rt::dev::GESTURE_SWIPE_UP,
                    "down" => rt::dev::GESTURE_SWIPE_DOWN,
                    _ => return String::from("kierunek: left, right, up albo down\n"),
                };
                trace::input(rt::dev::INPUT_GESTURE, code, 3);
                String::from("ok\n")
            }
            ["rescan"] => {
                self.search();
                self.status()
            }
            ["reset"] => {
                let mode = self.mode;
                for d in &mut self.devices {
                    let bus = &self.buses[d.bus];
                    d.reset(bus);
                    d.reconfigure(bus, mode);
                }
                self.devices_text()
            }
            ["mode", m] => {
                self.mode = match *m {
                    "auto" => Mode::Auto,
                    "touch" => Mode::Touch,
                    "mouse" => Mode::Mouse,
                    _ => return String::from("tryby: auto, touch, mouse"),
                };
                alloc::format!("tryb {:?}; `touchpad rescan`, aby zastosować", self.mode)
            }
            ["speed", s, ..] => {
                let speed = match (*s, dec(s)) {
                    ("fw", _) => Speed::Firmware,
                    (_, Some(khz)) if (10..=1000).contains(&khz) => Speed::Khz(khz),
                    _ => return String::from("speed fw|<10..1000 kHz> [<zegar MHz>]"),
                };
                let clock = arg(2, dec);
                for b in &mut self.buses {
                    b.set_speed(speed, clock);
                }
                say!("prędkość {speed:?}, zegar {:?} MHz", clock);
                self.buses_text()
            }
            ["pause"] => {
                self.paused = true;
                String::from("odpytywanie wstrzymane")
            }
            ["resume"] => {
                self.paused = false;
                String::from("odpytywanie wznowione")
            }
            ["probe", bus, addr] => match self.bus_addr(Some(bus), Some(addr)) {
                Err(e) => e,
                Ok((b, a)) => match device::probe(&self.buses[b], a) {
                    Probe::Absent => String::from("brak odpowiedzi (NACK)"),
                    Probe::Other(why) => alloc::format!("odpowiada, ale to nie HID: {why}"),
                    Probe::Found(desc) => {
                        self.devices.retain(|d| !(d.bus == b && d.addr == a));
                        let dev = Device::attach(&self.buses[b], b, a, desc, self.mode);
                        let text = dev.describe(&self.buses[b]);
                        self.devices.push(dev);
                        text
                    }
                },
            },
            ["read", bus, addr, ..] => match (self.bus_addr(Some(bus), Some(addr)), arg(3, hex), arg(4, dec)) {
                (Err(e), _, _) => e,
                (Ok((b, a)), Some(reg), Some(n)) => self.transfer_result(b, a, &(reg as u16).to_le_bytes(), n as usize),
                _ => String::from("read <bus> <adres> <rejestr> <liczba bajtów>"),
            },
            ["recv", bus, addr, ..] => match (self.bus_addr(Some(bus), Some(addr)), arg(3, dec)) {
                (Err(e), _) => e,
                (Ok((b, a)), Some(n)) => self.transfer_result(b, a, &[], n as usize),
                _ => String::from("recv <bus> <adres> <liczba bajtów>"),
            },
            ["send", bus, addr, bytes @ ..] if !bytes.is_empty() => match self.bus_addr(Some(bus), Some(addr)) {
                Err(e) => e,
                Ok((b, a)) => {
                    let data: Option<Vec<u8>> = bytes.iter().map(|s| hex(s).and_then(|v| u8::try_from(v).ok())).collect();
                    match data {
                        Some(d) => self.transfer_result(b, a, &d, 0),
                        None => String::from("bajty podaj szesnastkowo, np. 05 00 00 08"),
                    }
                }
            },
            [] | ["help"] => String::from(HELP),
            _ => alloc::format!("nieznana komenda: {line}\n{HELP}"),
        }
    }
}

impl Scheme for Daemon {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        let name = path.trim_matches('/');
        let ctl = name == "ctl" && flags & O_WRITE != 0;
        if flags & O_WRITE != 0 && !ctl {
            return Err(Error::ReadOnly);
        }
        if (ctl || name == "scan") && !privileged() {
            return Err(Error::Denied);
        }
        let (data, dir) = if name.is_empty() {
            (FILES.join("\n") + "\n", true)
        } else {
            (self.content(name).ok_or(Error::NotFound)?, false)
        };
        Ok(self.handles.insert(Handle { data: data.into_bytes(), pos: 0, ctl, dir }))
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        let start = h.pos.min(h.data.len());
        let n = buf.len().min(h.data.len() - start);
        buf[..n].copy_from_slice(&h.data[start..start + n]);
        h.pos += n;
        Ok(n)
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        if !self.handles.get(id)?.ctl {
            return Err(Error::ReadOnly);
        }
        let line = core::str::from_utf8(data).map_err(|_| Error::Invalid)?.trim();
        detail!("ctl: {line}");
        self.result = self.command(line);
        if !self.result.ends_with('\n') {
            self.result.push('\n');
        }
        Ok(data.len())
    }

    fn seek(&mut self, id: usize, offset: i64, whence: usize) -> Result<u64> {
        let h = self.handles.get(id)?;
        let base = match whence {
            rt::fs::SEEK_SET => 0,
            rt::fs::SEEK_CUR => h.pos as i64,
            rt::fs::SEEK_END => h.data.len() as i64,
            _ => return Err(Error::Invalid),
        };
        let target = base.checked_add(offset).filter(|t| *t >= 0).ok_or(Error::Invalid)?;
        h.pos = target as usize;
        Ok(target as u64)
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let h = self.handles.get(id)?;
        let kind = if h.dir { KIND_DIR } else { KIND_FILE };
        Ok(Stat { kind, mode: 0o444, size: h.data.len() as u64, nlink: 1, ..Stat::default() })
    }
}
