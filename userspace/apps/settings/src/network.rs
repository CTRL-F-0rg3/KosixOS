//! The Network page: wired interfaces from netd, and what the hardware
//! offers for Wi-Fi, Bluetooth and USB tethering.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::hw::{PciDev, UsbDev, UsbDriver};
use rt::i18n::{tr, trf};
use sys_app::sys_widgets::icons::{Icon, draw_icon};
use sys_app::sys_widgets::{Column, Row, Ui};
use sys_app::vise::{Align, Color, Rect, Weight};

const CARD_H: i32 = 64;
const GOOD: u32 = 0x22C55E;
const WARN: u32 = 0xF59E0B;
const OFF: u32 = 0x94A3B8;
const BT_REFRESH_MS: u64 = 1000;
const BT_SHOWN: usize = 8;

const PCI_NETWORK: u8 = 0x02;
const PCI_WIRELESS: u8 = 0x80;
const USB_WIRELESS: u8 = 0xE0;
const USB_CDC: u8 = 0x02;

struct Status {
    text: String,
    color: u32,
}

struct Wired {
    name: String,
    model: String,
    up: bool,
    address: String,
}

struct BtDevice {
    addr: String,
    le: bool,
    rssi: String,
    kind: String,
    name: String,
}

pub struct NetworkPage {
    wired: Vec<Wired>,
    unsupported: Vec<String>,
    wifi: Status,
    bluetooth: Status,
    bt_ready: bool,
    bt_scanning: bool,
    bt_devices: Vec<BtDevice>,
    tethering: Status,
    routes: String,
    dns: String,
    ping: String,
    next_refresh: u64,
}

fn pci_vendor(id: u16) -> &'static str {
    match id {
        0x8086 => "Intel",
        0x10EC => "Realtek",
        0x14E4 => "Broadcom",
        0x168C | 0x17CB => "Qualcomm Atheros",
        0x14C3 => "MediaTek",
        0x1AF4 => "virtio",
        _ => "?",
    }
}

fn usb_vendor(id: u16) -> &'static str {
    match id {
        0x8087 => "Intel",
        0x0BDA => "Realtek",
        0x0A5C => "Broadcom",
        0x0CF3 | 0x05C6 => "Qualcomm",
        0x0E8D => "MediaTek",
        0x04E8 => "Samsung",
        0x18D1 => "Google",
        0x05AC => "Apple",
        0x2717 => "Xiaomi",
        0x12D1 => "Huawei",
        0x22B8 => "Motorola",
        0x0525 => "Netchip",
        _ => "?",
    }
}

/// Parses a line of `net:/interfaces`: fields separated by two spaces.
fn wired(line: &str) -> Option<Wired> {
    let fields: Vec<&str> = line.split("  ").map(str::trim).filter(|f| !f.is_empty()).collect();
    if fields.len() < 6 || fields[0] == "lo" {
        return None;
    }
    Some(Wired {
        name: String::from(fields[0]),
        model: format!("{} {}", fields[1], fields[2]),
        up: fields[4].contains("up"),
        address: String::from(fields[5]),
    })
}

fn wifi(pci: &[PciDev]) -> Status {
    match pci.iter().find(|d| d.class == PCI_NETWORK && d.subclass == PCI_WIRELESS) {
        Some(d) => Status {
            text: trf("Karta {} {}:{} — sterownik Wi-Fi jeszcze nie powstał", &[pci_vendor(d.vendor), &format!("{:04x}", d.vendor), &format!("{:04x}", d.device)]),
            color: WARN,
        },
        None => Status { text: String::from(tr("Nie wykryto karty Wi-Fi")), color: OFF },
    }
}

fn is_bluetooth(d: &UsbDev) -> bool {
    let bt = |c: &[u8; 3]| c[0] == USB_WIRELESS && c[1] == 0x01 && c[2] == 0x01;
    bt(&[d.class, d.subclass, d.protocol]) || d.interfaces().iter().any(bt)
}

/// `key: value` lines of bt:/status.
fn field<'a>(status: &'a str, key: &str) -> &'a str {
    status.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':')).map_or("", str::trim)
}

fn bluetooth(usb: &[UsbDev], status: &str) -> Status {
    let adapter = field(status, "adapter");
    let what = || match usb.iter().find(|d| is_bluetooth(d)) {
        Some(d) => format!("{} {:04x}:{:04x}", usb_vendor(d.vendor), d.vendor, d.product),
        None => String::from(adapter),
    };
    match field(status, "state") {
        "ready" => {
            let address = field(status, "address");
            let manufacturer = field(status, "manufacturer");
            let text = if manufacturer.is_empty() { trf("Włączony · {}", &[address]) } else { trf("Włączony · {} · {}", &[address, manufacturer]) };
            Status { text, color: GOOD }
        }
        "starting" => Status { text: trf("Uruchamianie adaptera {}…", &[&what()]), color: WARN },
        "needs-firmware" => Status { text: trf("Adapter {} potrzebuje firmware producenta, którego KosixOS jeszcze nie wgrywa", &[&what()]), color: WARN },
        "failed" => Status { text: trf("Adapter {} nie odpowiada", &[&what()]), color: WARN },
        _ => match usb.iter().find(|d| is_bluetooth(d)) {
            Some(d) if d.driver() != UsbDriver::Bluetooth => Status {
                text: trf("Adapter {} {} — brak sterownika", &[usb_vendor(d.vendor), &format!("{:04x}:{:04x}", d.vendor, d.product)]),
                color: WARN,
            },
            Some(_) => Status { text: String::from(tr("Usługa Bluetooth (btd) nie działa")), color: WARN },
            None => Status { text: String::from(tr("Nie wykryto adaptera Bluetooth")), color: OFF },
        },
    }
}

fn bt_devices(list: &str) -> Vec<BtDevice> {
    list.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 5).then(|| BtDevice { addr: f[0].into(), le: f[1] == "le", rssi: f[2].into(), kind: f[3].into(), name: f[4].into() })
        })
        .collect()
}

/// The protocol a phone offers for sharing its connection, if any.
fn tethering_protocol(d: &UsbDev) -> Option<&'static str> {
    d.interfaces().iter().find_map(|i| match (i[0], i[1], i[2]) {
        (USB_WIRELESS, 0x01, 0x03) | (USB_CDC, 0x02, 0xFF) => Some("RNDIS"),
        (USB_CDC, 0x06, _) => Some("CDC-ECM"),
        (USB_CDC, 0x0D, _) => Some("CDC-NCM"),
        _ => None,
    })
}

fn tethering(usb: &[UsbDev], ifaces: &[Wired]) -> Status {
    if let Some(i) = ifaces.iter().find(|w| w.name.starts_with("usb") && w.up) {
        return match i.address.parse::<core::net::Ipv4Addr>() {
            Ok(_) => Status { text: trf("Połączono przez {} · {} · {}", &[&i.name, &i.address, &i.model]), color: GOOD },
            Err(_) => Status { text: trf("{}: czekam na adres od telefonu (DHCP)…", &[&i.name]), color: WARN },
        };
    }
    let phone = usb.iter().find_map(|d| tethering_protocol(d).map(|p| (d, p)));
    match phone {
        Some((d, protocol)) if d.driver() == UsbDriver::Net => Status {
            text: trf("Telefon {} {} ({}) podłączony — uruchamianie…", &[usb_vendor(d.vendor), &format!("{:04x}:{:04x}", d.vendor, d.product), protocol]),
            color: WARN,
        },
        Some((d, protocol)) => Status {
            text: trf("Telefon {} {} ({}) — ten protokół nie jest jeszcze obsługiwany", &[usb_vendor(d.vendor), &format!("{:04x}:{:04x}", d.vendor, d.product), protocol]),
            color: WARN,
        },
        None => Status { text: String::from(tr("Podłącz telefon kablem i włącz w nim tethering USB")), color: OFF },
    }
}

fn read(path: &str) -> String {
    rt::fs::read_to_string(path).unwrap_or_default()
}

impl NetworkPage {
    pub fn load() -> NetworkPage {
        let interfaces = read("net:/interfaces");
        let wired_list: Vec<Wired> = interfaces.lines().filter_map(wired).collect();
        let unsupported = interfaces.lines().filter(|l| l.contains('@')).map(String::from).collect();
        let pci = rt::hw::pci_devices();
        let usb = rt::hw::usb_devices();
        let bt_status = read("bt:/status");
        let tethering = tethering(&usb, &wired_list);
        NetworkPage {
            wired: wired_list.into_iter().filter(|w| !w.name.starts_with("usb")).collect(),
            unsupported,
            wifi: wifi(&pci),
            bluetooth: bluetooth(&usb, &bt_status),
            bt_ready: field(&bt_status, "state") == "ready",
            bt_scanning: field(&bt_status, "scanning") == "yes",
            bt_devices: bt_devices(&read("bt:/devices")),
            tethering,
            routes: read("net:/routes"),
            dns: read("/etc/resolv.conf").lines().filter_map(|l| l.strip_prefix("nameserver")).map(str::trim).collect::<Vec<_>>().join(", "),
            ping: String::new(),
            next_refresh: 0,
        }
    }

    fn card(ui: &mut Ui, rect: Rect, icon: Icon, title: &str, status: &str, color: u32) {
        let p = ui.theme.palette;
        ui.canvas.fill_rounded(rect, ui.theme.metrics.radius_small, p.surface);
        let badge = Rect::new(rect.x + 12, rect.y + (rect.h - 40) / 2, 40, 40);
        ui.canvas.fill_rounded(badge, 10, p.accent.fade(40));
        draw_icon(ui.canvas, icon, badge.centered(22, 22), p.accent);
        let text_x = badge.right() + 14;
        let text_w = rect.right() - text_x - 30;
        ui.text(Rect::new(text_x, rect.y + 11, text_w, 20), title, 14, Weight::Medium, p.text, Align::Left);
        ui.text(Rect::new(text_x, rect.y + 33, text_w, 18), status, 12, Weight::Regular, p.text_dim, Align::Left);
        ui.canvas.fill_circle(rect.right() - 18, rect.y + rect.h / 2, 5, Color::hex(color));
    }

    fn draw_bluetooth(&mut self, ui: &mut Ui, col: &mut Column) {
        let p = ui.theme.palette;
        let mut row = Row::new(col.next(34), 8);
        let label = if self.bt_scanning { tr("Zatrzymaj") } else { tr("Szukaj urządzeń") };
        if ui.button(row.next(170), label) {
            let command: &[u8] = if self.bt_scanning { b"stop" } else { b"scan" };
            let _ = rt::fs::write("bt:/ctl", command);
            self.bt_scanning = !self.bt_scanning;
            self.next_refresh = rt::time::now_ms() + BT_REFRESH_MS;
        }
        let summary = if self.bt_scanning {
            trf("Szukanie… znaleziono: {}", &[&format!("{}", self.bt_devices.len())])
        } else {
            trf("Znaleziono: {}", &[&format!("{}", self.bt_devices.len())])
        };
        ui.text(row.rest(), &summary, 12, Weight::Regular, p.text_dim, Align::Left);
        for d in self.bt_devices.iter().take(BT_SHOWN) {
            let name = if d.name.is_empty() { tr("(bez nazwy)") } else { &d.name };
            let kind = if d.le { "BLE" } else if d.kind.is_empty() { "BR/EDR" } else { &d.kind };
            let rssi = if d.rssi.is_empty() { String::new() } else { format!("{} dBm", d.rssi) };
            let mut line = Row::new(col.next(20), 8);
            ui.text(line.next(260), name, 13, Weight::Medium, p.text, Align::Left);
            ui.text(line.next(170), &d.addr, 12, Weight::Mono, p.text_dim, Align::Left);
            ui.text(line.next(90), kind, 12, Weight::Regular, p.text_dim, Align::Left);
            ui.text(line.rest(), &rssi, 12, Weight::Regular, p.text_dim, Align::Left);
        }
        col.skip(4);
    }

    /// While a Bluetooth scan runs, its results are read again now and then.
    pub fn tick(&mut self) -> bool {
        if !self.bt_scanning || rt::time::now_ms() < self.next_refresh {
            return false;
        }
        let status = read("bt:/status");
        self.bt_scanning = field(&status, "scanning") == "yes";
        self.bt_devices = bt_devices(&read("bt:/devices"));
        self.next_refresh = rt::time::now_ms() + BT_REFRESH_MS;
        true
    }

    pub fn draw(&mut self, ui: &mut Ui, mut col: Column) {
        let mut head = Row::new(col.next(32), 8);
        ui.heading(head.next(300), tr("Sieć"));
        if ui.button(head.from_right(110), tr("Odśwież")) {
            *self = NetworkPage::load();
        }
        col.skip(4);

        if self.wired.is_empty() {
            Self::card(ui, col.next(CARD_H), Icon::Globe, "Ethernet", tr("Brak połączenia kablowego"), OFF);
        }
        for w in &self.wired {
            let status = if w.up { trf("Połączono · {}", &[&w.address]) } else { String::from(tr("Kabel odłączony")) };
            let title = format!("Ethernet {} · {}", w.name, w.model);
            Self::card(ui, col.next(CARD_H), Icon::Globe, &title, &status, if w.up { GOOD } else { OFF });
        }
        Self::card(ui, col.next(CARD_H), Icon::Wifi, "Wi-Fi", &self.wifi.text, self.wifi.color);
        Self::card(ui, col.next(CARD_H), Icon::Bluetooth, "Bluetooth", &self.bluetooth.text, self.bluetooth.color);
        if self.bt_ready {
            self.draw_bluetooth(ui, &mut col);
        }
        Self::card(ui, col.next(CARD_H), Icon::Usb, tr("Tethering USB"), &self.tethering.text, self.tethering.color);

        col.skip(8);
        let p = ui.theme.palette;
        ui.text(col.next(20), tr("Szczegóły"), 13, Weight::Bold, p.text, Align::Left);
        let gateway = self.routes.lines().next().unwrap_or("—");
        ui.text(col.next(18), &trf("Trasa: {}", &[gateway]), 12, Weight::Mono, p.text_dim, Align::Left);
        let dns = if self.dns.is_empty() { "—" } else { &self.dns };
        ui.text(col.next(18), &trf("DNS: {}", &[dns]), 12, Weight::Mono, p.text_dim, Align::Left);
        for line in &self.unsupported {
            ui.text(col.next(18), line, 12, Weight::Mono, p.text_dim, Align::Left);
        }
        col.skip(4);
        let mut row = Row::new(col.next(34), 8);
        if ui.button(row.next(150), "Ping 1.1.1.1") {
            self.ping = read("net:/ping/1.1.1.1");
        }
        let answer = self.ping.lines().last().unwrap_or("");
        ui.text(row.rest(), answer, 12, Weight::Mono, p.text_dim, Align::Left);
    }
}
