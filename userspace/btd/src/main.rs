#![no_std]
#![no_main]

//! Bluetooth daemon. Talks HCI to the adapters the kernel found (btusb) and
//! serves what it learns as the `bt:` scheme:
//!   bt:/status    adapter, address, state, scanning (key: value lines)
//!   bt:/devices   devices heard in the last scan: address, type, rssi, kind, name
//!   bt:/ctl       write "scan" or "stop"
//! Pairing and profiles (audio, input) are not done yet.

extern crate alloc;

mod hci;

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::fs::{Error, KIND_DIR, KIND_FILE, O_WRITE, Result, Stat};
use rt::hw::{self, HCI_COMMAND, HCI_EVENT, PktDev, PktKind};
use rt::println;
use rt::scheme::{Handles, Scheme, Server, normalize};
use rt::time;

rt::entry!(main);

const LOCAL_NAME: &str = "KosixOS";
const ADAPTER_SCAN_MS: u64 = 1000;
const ACTIVE_POLL_MS: u64 = 20;
const COMMAND_TIMEOUT_MS: u64 = 3000;
const LE_SCAN_MS: u64 = 10_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Starting,
    Ready,
    /// The controller does not answer standard commands: it waits for
    /// vendor firmware (Intel, Realtek), which btd cannot load yet.
    NeedsFirmware,
    Failed,
    Gone,
}

struct Device {
    addr: [u8; 6],
    le: bool,
    rssi: Option<i8>,
    class: u32,
    page_scan_mode: u8,
    name: Option<String>,
}

struct Adapter {
    handle: usize,
    vendor: u16,
    product: u16,
    model: String,
    state: State,
    addr: Option<[u8; 6]>,
    manufacturer: Option<u16>,
    hci_version: u8,
    queue: VecDeque<Vec<u8>>,
    /// Opcode of the command the controller has not answered yet.
    waiting: Option<(u16, u64)>,
    inquiring: bool,
    le_scan_until: Option<u64>,
    names: VecDeque<[u8; 6]>,
    asking_name: bool,
    devices: Vec<Device>,
}

impl Adapter {
    fn new(dev: &PktDev) -> Adapter {
        let mut a = Adapter {
            handle: dev.handle(),
            vendor: dev.vendor,
            product: dev.product,
            model: String::from(dev.model()),
            state: State::Starting,
            addr: None,
            manufacturer: None,
            hci_version: 0,
            queue: VecDeque::new(),
            waiting: None,
            inquiring: false,
            le_scan_until: None,
            names: VecDeque::new(),
            asking_name: false,
            devices: Vec::new(),
        };
        for c in [
            hci::command(hci::RESET, &[]),
            hci::command(hci::READ_LOCAL_VERSION, &[]),
            hci::command(hci::READ_BD_ADDR, &[]),
            hci::command(hci::SET_EVENT_MASK, &hci::EVENT_MASK.to_le_bytes()),
            hci::command(hci::LE_SET_EVENT_MASK, &hci::LE_EVENT_MASK.to_le_bytes()),
            hci::command(hci::WRITE_INQUIRY_MODE, &[2]),
            hci::local_name(LOCAL_NAME),
        ] {
            a.queue.push_back(c);
        }
        a
    }

    fn scanning(&self) -> bool {
        self.inquiring || self.le_scan_until.is_some() || self.asking_name || !self.names.is_empty()
    }

    fn scan(&mut self) {
        if self.state != State::Ready || self.scanning() {
            return;
        }
        self.devices.clear();
        self.inquiring = true;
        self.le_scan_until = Some(time::now_ms() + LE_SCAN_MS);
        self.queue.push_back(hci::le_scan_parameters());
        self.queue.push_back(hci::le_scan(true));
        self.queue.push_back(hci::inquiry());
    }

    fn stop(&mut self) {
        if self.inquiring {
            self.queue.push_back(hci::command(hci::INQUIRY_CANCEL, &[]));
            self.inquiring = false;
        }
        if self.le_scan_until.take().is_some() {
            self.queue.push_back(hci::le_scan(false));
        }
        self.names.clear();
    }

    fn send_next(&mut self) {
        if self.waiting.is_some() || self.state == State::Gone {
            return;
        }
        let Some(cmd) = self.queue.pop_front() else { return };
        let opcode = u16::from_le_bytes([cmd[0], cmd[1]]);
        match hw::pkt_send(self.handle, HCI_COMMAND, &cmd) {
            Ok(true) => self.waiting = Some((opcode, time::now_ms())),
            Ok(false) => self.queue.push_front(cmd),
            Err(_) => self.state = State::Gone,
        }
    }

    fn timed_out(&mut self) {
        let Some((opcode, since)) = self.waiting else { return };
        if time::now_ms() - since < COMMAND_TIMEOUT_MS {
            return;
        }
        self.waiting = None;
        if self.state == State::Starting {
            self.queue.clear();
            self.state = if matches!(self.vendor, 0x8087 | 0x0BDA) { State::NeedsFirmware } else { State::Failed };
            println!("[btd] {:04x}:{:04x}: brak odpowiedzi na polecenie {opcode:04x}", self.vendor, self.product);
        }
    }

    fn completed(&mut self, opcode: u16, status: u8, ret: &[u8]) {
        if self.waiting.is_some_and(|(o, _)| o == opcode) {
            self.waiting = None;
        }
        match opcode {
            hci::RESET if status != 0 => {
                self.queue.clear();
                self.state = State::Failed;
            }
            hci::READ_LOCAL_VERSION if status == 0 => {
                self.hci_version = ret.first().copied().unwrap_or(0);
                self.manufacturer = ret.get(4..6).map(|m| u16::from_le_bytes([m[0], m[1]]));
            }
            hci::READ_BD_ADDR => {
                self.addr = hci::addr_at(ret, 0).filter(|_| status == 0);
                if self.addr.is_none() {
                    self.queue.clear();
                    self.state = State::NeedsFirmware;
                }
            }
            hci::WRITE_LOCAL_NAME if self.state == State::Starting => {
                self.state = State::Ready;
                let addr = self.addr.as_ref().map_or_else(String::new, hci::addr_text);
                println!("[btd] adapter {:04x}:{:04x} gotowy, adres {addr}", self.vendor, self.product);
            }
            hci::INQUIRY if status != 0 => self.inquiring = false,
            hci::LE_SET_SCAN_ENABLE if status != 0 => self.le_scan_until = None,
            hci::REMOTE_NAME_REQUEST if status != 0 => self.asking_name = false,
            _ => {}
        }
    }

    fn found(&mut self, f: hci::Found) {
        match self.devices.iter_mut().find(|d| d.addr == f.addr) {
            Some(d) => {
                d.rssi = f.rssi.or(d.rssi);
                if f.name.is_some() {
                    d.name = f.name;
                }
                if f.class != 0 {
                    d.class = f.class;
                }
            }
            None => self.devices.push(Device { addr: f.addr, le: f.le, rssi: f.rssi, class: f.class, page_scan_mode: f.page_scan_mode, name: f.name }),
        }
    }

    fn event(&mut self, p: &[u8]) {
        let (Some(&code), Some(params)) = (p.first(), p.get(2..)) else { return };
        match code {
            hci::EV_COMMAND_COMPLETE if params.len() >= 3 => {
                let opcode = u16::from_le_bytes([params[1], params[2]]);
                let status = params.get(3).copied().unwrap_or(0);
                self.completed(opcode, status, params.get(4..).unwrap_or(&[]));
            }
            hci::EV_COMMAND_STATUS if params.len() >= 4 => {
                let opcode = u16::from_le_bytes([params[2], params[3]]);
                self.completed(opcode, params[0], &[]);
            }
            hci::EV_INQUIRY_RESULT | hci::EV_INQUIRY_RESULT_RSSI | hci::EV_EXTENDED_INQUIRY_RESULT => {
                for f in hci::inquiry_results(code, params) {
                    self.found(f);
                }
            }
            hci::EV_INQUIRY_COMPLETE => {
                self.inquiring = false;
                // classic devices without a name in their inquiry answer
                self.names = self.devices.iter().filter(|d| !d.le && d.name.is_none()).map(|d| d.addr).collect();
            }
            hci::EV_REMOTE_NAME if params.len() >= 7 => {
                self.asking_name = false;
                let addr = hci::addr_at(params, 1).unwrap_or_default();
                if params[0] == 0
                    && let Some(d) = self.devices.iter_mut().find(|d| d.addr == addr)
                {
                    d.name = Some(hci::text(params.get(7..).unwrap_or(&[])));
                }
            }
            hci::EV_LE_META if params.first() == Some(&hci::LE_ADVERTISING_REPORT) => {
                for f in hci::advertising_reports(&params[1..]) {
                    self.found(f);
                }
            }
            _ => {}
        }
    }

    fn poll(&mut self) -> bool {
        let mut buf = [0u8; hw::PKT_MAX_LEN];
        let mut any = false;
        loop {
            match hw::pkt_recv(self.handle, &mut buf) {
                Ok(Some((kind, n))) => {
                    any = true;
                    if kind == HCI_EVENT {
                        self.event(&buf[..n]);
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    self.state = State::Gone;
                    return false;
                }
            }
        }
        if self.le_scan_until.is_some_and(|t| time::now_ms() >= t) {
            self.le_scan_until = None;
            self.queue.push_back(hci::le_scan(false));
        }
        if !self.inquiring && !self.asking_name && self.waiting.is_none() {
            if let Some(addr) = self.names.pop_front() {
                let mode = self.devices.iter().find(|d| d.addr == addr).map_or(1, |d| d.page_scan_mode);
                self.queue.push_back(hci::remote_name(&addr, mode));
                self.asking_name = true;
            }
        }
        self.timed_out();
        self.send_next();
        any
    }

    fn status(&self) -> String {
        let state = match self.state {
            State::Starting => "starting",
            State::Ready => "ready",
            State::NeedsFirmware => "needs-firmware",
            State::Failed => "failed",
            State::Gone => "gone",
        };
        let manufacturer = self.manufacturer.map_or_else(String::new, |m| format!("{} ({m})", hci::manufacturer(m)));
        format!(
            "adapter: {:04x}:{:04x} {}\naddress: {}\nstate: {state}\nscanning: {}\nmanufacturer: {manufacturer}\nhci: {}\n",
            self.vendor,
            self.product,
            self.model,
            self.addr.as_ref().map_or_else(String::new, hci::addr_text),
            if self.scanning() { "yes" } else { "no" },
            self.hci_version
        )
    }

    fn device_lines(&self) -> String {
        let mut s = String::new();
        let mut list: Vec<&Device> = self.devices.iter().collect();
        list.sort_by_key(|d| core::cmp::Reverse(d.rssi.unwrap_or(-128)));
        for d in list {
            let rssi = d.rssi.map_or_else(String::new, |r| format!("{r}"));
            let kind = if d.le { "le" } else { hci::class_name(d.class) };
            s.push_str(&format!("{}\t{}\t{rssi}\t{kind}\t{}\n", hci::addr_text(&d.addr), if d.le { "le" } else { "bredr" }, d.name.as_deref().unwrap_or("")));
        }
        s
    }
}

struct Daemon {
    adapters: Vec<Adapter>,
    seen: Vec<usize>,
    next_search: u64,
    handles: Handles<(String, Vec<u8>, usize)>,
}

impl Daemon {
    fn search(&mut self) {
        let now = time::now_ms();
        if now < self.next_search {
            return;
        }
        self.next_search = now + ADAPTER_SCAN_MS;
        for dev in hw::pkt_devices() {
            if dev.kind() == PktKind::Hci && dev.present() && !self.seen.contains(&dev.handle()) {
                self.seen.push(dev.handle());
                println!("[btd] adapter {:04x}:{:04x} {}", dev.vendor, dev.product, dev.model());
                self.adapters.push(Adapter::new(&dev));
            }
        }
        self.adapters.retain(|a| a.state != State::Gone);
    }

    fn active(&mut self) -> Option<&mut Adapter> {
        self.adapters.iter_mut().find(|a| a.state != State::Gone)
    }

    fn poll(&mut self) -> bool {
        self.search();
        let mut any = false;
        for a in &mut self.adapters {
            any |= a.poll();
        }
        any
    }

    fn busy(&self) -> bool {
        self.adapters.iter().any(|a| a.state == State::Starting || a.scanning() || a.waiting.is_some() || !a.queue.is_empty())
    }

    fn file(&mut self, name: &str) -> Option<String> {
        Some(match name {
            "" => String::from("status\ndevices\nctl\n"),
            "status" => self.active().map_or_else(|| String::from("adapter: \nstate: none\nscanning: no\n"), |a| a.status()),
            "devices" => self.active().map_or_else(String::new, |a| a.device_lines()),
            "ctl" => String::new(),
            _ => return None,
        })
    }
}

impl Scheme for Daemon {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        let name = String::from(normalize(path).trim_start_matches('/'));
        if flags & O_WRITE != 0 && name != "ctl" {
            return Err(Error::ReadOnly);
        }
        let data = self.file(&name).ok_or(Error::NotFound)?;
        Ok(self.handles.insert((name, data.into_bytes(), 0)))
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let (_, data, pos) = self.handles.get(id)?;
        let start = (*pos).min(data.len());
        let n = buf.len().min(data.len() - start);
        buf[..n].copy_from_slice(&data[start..start + n]);
        *pos += n;
        Ok(n)
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        let (name, _, _) = self.handles.get(id)?;
        if name != "ctl" {
            return Err(Error::ReadOnly);
        }
        let command = core::str::from_utf8(data).map_err(|_| Error::Invalid)?.trim();
        let adapter = self.active().ok_or(Error::NotFound)?;
        match command {
            "scan" => adapter.scan(),
            "stop" => adapter.stop(),
            _ => return Err(Error::Invalid),
        }
        Ok(data.len())
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let (name, data, _) = self.handles.get(id)?;
        let kind = if name.is_empty() { KIND_DIR } else { KIND_FILE };
        Ok(Stat { kind, mode: 0o644, size: data.len() as u64, nlink: 1, ..Stat::default() })
    }
}

fn main() {
    let mut daemon = Daemon { adapters: Vec::new(), seen: Vec::new(), next_search: 0, handles: Handles::default() };
    let mut server = Server::default();
    if let Err(e) = server.register("bt") {
        println!("[btd] nie można utworzyć schematu bt: {}", e.message());
        return;
    }
    loop {
        while server.serve_once(&mut [("bt", &mut daemon)], true) {}
        if !daemon.poll() {
            let idle = if daemon.busy() { ACTIVE_POLL_MS } else { ADAPTER_SCAN_MS };
            server.serve_within(&mut [("bt", &mut daemon)], idle);
        }
    }
}
