#![no_std]
#![no_main]

//! i2chidd: HID over I2C (laptop touchpads, I2C mice and similar) on Intel
//! LPSS DesignWare I2C controllers, as a userspace driver.
//!
//! Without an AML interpreter the device is located by probing: slave
//! addresses come from I2cSerialBus descriptors in the ACPI tables plus the
//! usual touchpad addresses; a device answers with a 30 byte HID descriptor
//! at register 0x20 (Synaptics, Alps), 0x01 (Elan, Goodix, FocalTech) or 0x00.
//! The interrupt line (a GPIO) is not used: input reports are polled.
//!
//! The daemon serves the `i2c:` scheme with its state, logs and debug
//! commands; `touchpad` is the command line front end to it.

extern crate alloc;

mod acpi;
mod debug;
mod device;
mod dw;
mod hid;
mod touch;
mod trace;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use rt::scheme::Server;
use rt::time;

use device::{Device, Mode, Probe};
use dw::Controller;

rt::entry!(main);

const COMMON_ADDRS: [u16; 12] = [0x2C, 0x15, 0x2A, 0x10, 0x14, 0x20, 0x38, 0x24, 0x09, 0x41, 0x5D, 0x4B];
const RETRY_EVERY_MS: u64 = 5000;
const AUTOMATIC_SEARCHES: u32 = 6;

pub struct Daemon {
    buses: Vec<Controller>,
    hints: acpi::Hints,
    devices: Vec<Device>,
    mode: Mode,
    paused: bool,
    searches: u32,
    last_search: u64,
    last_input: u64,
    search_report: String,
    result: String,
    handles: rt::scheme::Handles<debug::Handle>,
}

impl Daemon {
    fn new() -> Daemon {
        let buses = dw::find_all();
        let hints = acpi::scan();
        say!(
            "{} kontroler(y) I2C, adresy z ACPI: {}{}",
            buses.len(),
            hints.addresses().len(),
            if hints.declares_hid { ", ACPI deklaruje urządzenie HID-over-I2C" } else { "" }
        );
        Daemon {
            buses,
            hints,
            devices: Vec::new(),
            mode: Mode::Auto,
            paused: false,
            searches: 0,
            last_search: 0,
            last_input: 0,
            search_report: String::new(),
            result: String::new(),
            handles: Default::default(),
        }
    }

    fn candidates(&self) -> Vec<u16> {
        let mut addrs = self.hints.addresses();
        for a in COMMON_ADDRS {
            if !addrs.contains(&a) {
                addrs.push(a);
            }
        }
        addrs
    }

    /// Probes every candidate address on every bus and attaches to all
    /// HID devices found, so a touchscreen found first cannot hide the pad.
    fn search(&mut self) {
        self.searches += 1;
        self.last_search = time::now_ms();
        self.devices.clear();
        let addrs = self.candidates();
        let mut report = String::new();
        for (bi, bus) in self.buses.iter().enumerate() {
            let mut answered = Vec::new();
            for &addr in &addrs {
                match device::probe(bus, addr) {
                    Probe::Found(desc) => {
                        self.devices.push(Device::attach(bus, bi, addr, desc, self.mode));
                        answered.push(alloc::format!("0x{addr:02x}=HID"));
                    }
                    Probe::Absent => {}
                    Probe::Other(why) => {
                        detail!("{} 0x{addr:02x}: {why}", bus.name);
                        answered.push(alloc::format!("0x{addr:02x}=?"));
                    }
                }
            }
            let _ = writeln!(report, "  {}: {}", bus.name, if answered.is_empty() { String::from("nic nie odpowiada") } else { answered.join(" ") });
        }
        self.search_report = report;
        let active = self.devices.iter().filter(|d| d.active()).count();
        if self.devices.is_empty() {
            say!(
                "nie znaleziono urządzenia HID na I2C (próba {}, {} adresów na {} magistralach)",
                self.searches,
                addrs.len(),
                self.buses.len()
            );
        } else {
            say!("urządzeń HID: {}, obsługiwanych: {active}", self.devices.len());
        }
    }

    fn wants_retry(&self) -> bool {
        self.wants_retry_later() && time::now_ms().saturating_sub(self.last_search) >= RETRY_EVERY_MS
    }

    /// Reads one report from each active device; true when any had one.
    fn poll(&mut self) -> bool {
        if self.paused {
            return false;
        }
        let mut any = false;
        for (i, dev) in self.devices.iter_mut().enumerate().filter(|(_, d)| d.active()) {
            if let Some(r) = dev.read_input(&self.buses[dev.bus]) {
                trace::raw(i, &r);
                dev.handle(&r);
                any = true;
            }
        }
        if any {
            self.last_input = time::now_ms();
        }
        any
    }

    /// Without an interrupt line the pad is polled: fast while in use, slower
    /// the longer it rests. With nothing to poll only requests wake the daemon.
    fn idle_sleep_ms(&self) -> u64 {
        if self.paused || !self.devices.iter().any(Device::active) {
            if self.wants_retry_later() {
                return RETRY_EVERY_MS.saturating_sub(time::now_ms().saturating_sub(self.last_search)).max(1);
            }
            return u64::MAX;
        }
        match time::now_ms().saturating_sub(self.last_input) {
            0..500 => 2,
            500..5000 => 10,
            _ => 25,
        }
    }

    fn wants_retry_later(&self) -> bool {
        !self.buses.is_empty() && !self.devices.iter().any(Device::active) && self.searches < AUTOMATIC_SEARCHES
    }
}

fn main() {
    let mut daemon = Daemon::new();
    let mut server = Server::default();
    if let Err(e) = server.register("i2c") {
        say!("nie można utworzyć schematu i2c: {}", e.message());
    }
    if !daemon.buses.is_empty() {
        daemon.search();
    }
    let _ = rt::proc::nice(0, -5);
    loop {
        while server.serve_once(&mut [("i2c", &mut daemon)], true) {}
        if daemon.wants_retry() {
            daemon.search();
        }
        if !daemon.poll() {
            let idle = daemon.idle_sleep_ms();
            server.serve_within(&mut [("i2c", &mut daemon)], idle);
        }
    }
}
