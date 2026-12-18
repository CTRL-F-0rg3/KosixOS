#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use sys_app::sys_widgets::{Column, Row, Ui, child, id};
use sys_app::vise::{Align, Color, Rect, Weight};
use sys_app::{App, Control, Frame};

rt::entry!(main);

const ROW: i32 = 58;

struct Device {
    location: String,
    vendor: u16,
    device: u16,
    class: u8,
    subclass: u8,
    prog_if: u8,
    usb: Option<Usb>,
}

/// What sys:/usb says about a USB device.
struct Usb {
    driver: String,
    ifaces: Vec<[u8; 3]>,
}

enum Support {
    Daemon(&'static str),
    Kernel(&'static str),
    /// A kernel driver that hands its data to a daemon.
    KernelAndDaemon(&'static str, &'static str),
    NotNeeded,
    Missing,
}

fn vendor_name(id: u16) -> &'static str {
    match id {
        0x8086 => "Intel",
        0x1002 => "AMD",
        0x10DE => "NVIDIA",
        0x10EC => "Realtek",
        0x1AF4 => "Red Hat (virtio)",
        0x1234 => "QEMU",
        0x1B36 => "Red Hat (QEMU)",
        0x14E4 => "Broadcom",
        0x168C => "Qualcomm Atheros",
        0x144D => "Samsung",
        0x15B7 => "Western Digital",
        0x1022 => "AMD",
        0x0627 => "QEMU",
        0x0525 => "Netchip",
        0x8087 => "Intel",
        0x0BDA => "Realtek",
        0x0A5C => "Broadcom",
        0x04E8 => "Samsung",
        0x18D1 => "Google",
        0x05AC => "Apple",
        0x2717 => "Xiaomi",
        0x12D1 => "Huawei",
        0x046D => "Logitech",
        0x2357 => "TP-Link",
        _ => "nieznany producent",
    }
}

fn usb_class_name(u: &Usb) -> &'static str {
    let has = |c: u8, sc: u8, pr: u8| u.ifaces.iter().any(|i| i[0] == c && (sc == 0xFF || i[1] == sc) && (pr == 0xFF || i[2] == pr));
    if has(0xE0, 0x01, 0x01) {
        "Adapter Bluetooth USB"
    } else if has(0xE0, 0x01, 0x03) || has(0x02, 0x02, 0xFF) || has(0xEF, 0x04, 0x01) {
        "Telefon (tethering RNDIS)"
    } else if has(0x02, 0x06, 0xFF) {
        "Karta sieciowa USB (CDC-ECM)"
    } else if has(0x02, 0x0D, 0xFF) {
        "Karta sieciowa USB (CDC-NCM)"
    } else if has(0x09, 0xFF, 0xFF) {
        "Koncentrator USB"
    } else if has(0x03, 0xFF, 0x01) {
        "Klawiatura USB"
    } else if has(0x03, 0xFF, 0x02) {
        "Mysz USB"
    } else if has(0x03, 0xFF, 0xFF) {
        "Urządzenie wejściowe USB"
    } else if has(0x08, 0xFF, 0xFF) {
        "Pamięć USB"
    } else if has(0x01, 0xFF, 0xFF) {
        "Dźwięk USB"
    } else if has(0x0E, 0xFF, 0xFF) {
        "Kamera USB"
    } else if has(0xFF, 0xFF, 0xFF) {
        "Urządzenie USB producenta (np. karta Wi-Fi)"
    } else {
        "Urządzenie USB"
    }
}

fn class_name(d: &Device) -> &'static str {
    if let Some(u) = &d.usb {
        return usb_class_name(u);
    }
    match (d.class, d.subclass) {
        (0x01, 0x06) => "Kontroler SATA (AHCI)",
        (0x01, 0x08) => "Dysk NVMe",
        (0x01, 0x01) => "Kontroler IDE",
        (0x01, _) => "Kontroler pamięci masowej",
        (0x02, 0x80) => "Karta Wi-Fi",
        (0x02, _) => "Karta sieciowa",
        (0x03, _) => "Karta graficzna",
        (0x04, 0x03) => "Karta dźwiękowa (HD Audio)",
        (0x04, _) => "Urządzenie multimedialne",
        (0x06, 0x00) => "Mostek główny",
        (0x06, 0x01) => "Mostek ISA / LPC",
        (0x06, 0x04) => "Mostek PCI",
        (0x06, _) => "Mostek",
        (0x0C, 0x03) => match d.prog_if {
            0x30 => "Kontroler USB 3 (xHCI)",
            0x20 => "Kontroler USB 2 (EHCI)",
            _ => "Kontroler USB",
        },
        (0x0C, 0x05) => "Kontroler SMBus",
        (0x0C, 0x80) | (0x0C, 0x09) => "Kontroler szeregowy / I²C",
        (0x08, _) => "Urządzenie systemowe",
        (0x0D, _) => "Kontroler bezprzewodowy",
        _ => "Inne urządzenie",
    }
}

/// Which of the Intel GPU drivers takes the device (see /etc/sys/drivers.conf).
fn intel_driver(id: u16) -> &'static str {
    match id >> 8 {
        0x0A if id >= 0x0A30 => "intel-gen9",
        0x00 | 0x01 | 0x04 | 0x0A | 0x0C | 0x0D | 0x0F => "intel-gen7",
        0x9A | 0x4C | 0x46 | 0xA7 => "intel-gen12",
        0x49 | 0x56 | 0xE2 => "intel-arc",
        _ => "intel-gen9",
    }
}

fn support(d: &Device) -> Support {
    if let Some(u) = &d.usb {
        return match u.driver.as_str() {
            "hub" => Support::Kernel("hub"),
            "hid" => Support::Kernel("hid"),
            "storage" => Support::Kernel("usb-storage"),
            "usbnet" => Support::KernelAndDaemon("usbnet", "netd"),
            "btusb" => Support::KernelAndDaemon("btusb", "btd"),
            _ => Support::Missing,
        };
    }
    match (d.class, d.subclass, d.vendor, d.device) {
        (0x02, 0x00, 0x8086, 0x1533 | 0x1539 | 0x15F2 | 0x15F3 | 0x125B | 0x125C) => Support::Missing,
        (0x02, 0x00, 0x8086, _) | (0x02, 0x00, 0x10EC, 0x8161 | 0x8168 | 0x8169 | 0x8136 | 0x8139) | (0x02, 0x00, 0x1AF4, _) => Support::Daemon("netd"),
        (0x02, _, _, _) => Support::Missing,
        (0x03, _, 0x8086, id) => Support::Daemon(intel_driver(id)),
        (0x03, _, 0x1002, _) => Support::Daemon("amd-gpu"),
        (0x03, _, 0x1AF4, _) => Support::Daemon("vgpu"),
        (0x03, _, _, _) => Support::Daemon("displayd"),
        (0x04, 0x03, _, _) => Support::Daemon("soundd"),
        (0x0C, 0x03, _, _) if d.prog_if == 0x30 => Support::Kernel("xhci"),
        (0x01, 0x08, _, _) => Support::Kernel("nvme"),
        (0x01, 0x06, _, _) => Support::Kernel("ahci"),
        (0x0C, 0x80 | 0x09, _, _) => Support::Daemon("i2chidd"),
        (0x06, _, _, _) | (0x08, _, _, _) | (0x0C, 0x05, _, _) => Support::NotNeeded,
        _ => Support::Missing,
    }
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s, 16).ok()
}

fn scan() -> Vec<Device> {
    let text = rt::fs::read_to_string("sys:/devices").unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let location = String::from(parts.next()?);
            let (v, d) = parts.next()?.split_once(':')?;
            let class = parts.next()?;
            let c = hex(class)?;
            Some(Device { location, vendor: hex(v)? as u16, device: hex(d)? as u16, class: (c >> 16) as u8, subclass: (c >> 8) as u8, prog_if: c as u8, usb: None })
        })
        .collect()
}

/// sys:/usb: vid:pid class speed driver interfaces
fn scan_usb() -> Vec<Device> {
    let text = rt::fs::read_to_string("sys:/usb").unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let (v, d) = f.first()?.split_once(':')?;
            let ifaces = f.get(4).map_or_else(Vec::new, |list| {
                list.split(',').filter_map(hex).map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect()
            });
            let usb = Usb { driver: String::from(*f.get(3)?), ifaces };
            let location = format!("USB {}", f.get(2)?);
            Some(Device { location, vendor: hex(v)? as u16, device: hex(d)? as u16, class: 0, subclass: 0, prog_if: 0, usb: Some(usb) })
        })
        .collect()
}

fn running() -> Vec<String> {
    let text = rt::fs::read_to_string("sys:/proc").unwrap_or_default();
    text.lines().skip(1).filter_map(|l| l.split_whitespace().last().map(String::from)).collect()
}

struct Manager {
    devices: Vec<Device>,
    processes: Vec<String>,
    selected: Option<usize>,
    scroll: i32,
}

impl Manager {
    fn refresh(&mut self) {
        self.devices = scan();
        self.devices.extend(scan_usb());
        self.processes = running();
    }

    fn status(&self, d: &Device) -> (String, Color) {
        match support(d) {
            Support::Daemon(name) if self.processes.iter().any(|p| p == name) => (format!("Sterownik {name} działa"), Color::hex(0x22C55E)),
            Support::Daemon(name) => (format!("Sterownik {name} zainstalowany, nie działa"), Color::hex(0xF59E0B)),
            Support::Kernel(name) => (format!("Wbudowany w jądro ({name})"), Color::hex(0x22C55E)),
            Support::KernelAndDaemon(kernel, daemon) if self.processes.iter().any(|p| p == daemon) => {
                (format!("Jądro ({kernel}) + {daemon} działa"), Color::hex(0x22C55E))
            }
            Support::KernelAndDaemon(kernel, daemon) => (format!("Jądro ({kernel}), {daemon} nie działa"), Color::hex(0xF59E0B)),
            Support::NotNeeded => (String::from("Nie wymaga sterownika"), Color::hex(0x94A3B8)),
            Support::Missing => (String::from("Brak sterownika"), Color::hex(0xEF4444)),
        }
    }

    fn summary(&self) -> String {
        let missing = self.devices.iter().filter(|d| matches!(support(d), Support::Missing)).count();
        let usb = self.devices.iter().filter(|d| d.usb.is_some()).count();
        format!("{} urządzeń PCI · {} USB · {} bez sterownika", self.devices.len() - usb, usb, missing)
    }
}

impl App for Manager {
    fn title(&self) -> String {
        String::from("Menedżer sterowników")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let p = ui.theme.palette;
        let mut col = Column::new(area.inset(20), 8);
        let mut header = Row::new(col.next(36), 8);
        ui.heading(header.next(360), "Sterowniki urządzeń");
        if ui.button(header.from_right(110), "Odśwież") {
            self.refresh();
        }
        ui.dim(col.next(20), &self.summary());
        let list = col.rest();
        if self.devices.is_empty() {
            ui.label(list, "Brak danych o urządzeniach (sys:/devices jest niedostępny).");
            return Control::Continue;
        }
        self.scroll = (self.scroll + ui.input.scroll * 40).clamp(0, (self.devices.len() as i32 * ROW - list.h).max(0));
        let clip = ui.canvas.push_clip(list);
        for (i, d) in self.devices.iter().enumerate() {
            let r = Rect::new(list.x, list.y + i as i32 * ROW - self.scroll, list.w, ROW - 6);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let resp = ui.interact(child(id("device"), i), r);
            let face = if self.selected == Some(i) { p.accent.fade(60) } else if resp.hovered { p.hover } else { p.surface };
            ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, face);
            if resp.clicked {
                self.selected = Some(i);
            }
            let (status, color) = self.status(d);
            ui.canvas.fill_rounded(Rect::new(r.x + 12, r.y + r.h / 2 - 5, 10, 10), 5, color);
            ui.text(Rect::new(r.x + 32, r.y + 6, r.w / 2, 22), class_name(d), 14, Weight::Medium, p.text, Align::Left);
            let ident = format!("{} · {:04x}:{:04x} · {}", vendor_name(d.vendor), d.vendor, d.device, d.location);
            ui.text(Rect::new(r.x + 32, r.y + 28, r.w / 2, 18), &ident, 12, Weight::Regular, p.text_dim, Align::Left);
            ui.text(Rect::new(r.x + r.w / 2, r.y, r.w / 2 - 14, r.h), &status, 13, Weight::Medium, color, Align::Right);
        }
        ui.canvas.restore_clip(clip);
        Control::Continue
    }

    fn tick(&mut self, _now: u64) -> Control {
        let fresh = running();
        if fresh != self.processes {
            self.processes = fresh;
            return Control::Redraw;
        }
        Control::Continue
    }

    fn idle_ms(&self) -> u64 {
        3000
    }
}

fn main() {
    let mut app = Manager { devices: Vec::new(), processes: Vec::new(), selected: None, scroll: 0 };
    app.refresh();
    sys_app::run(&mut app, 820, 560);
}
