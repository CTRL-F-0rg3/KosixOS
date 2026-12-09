#![no_std]
#![no_main]

extern crate alloc;

mod display;
mod platform;

use alloc::format;
use alloc::string::String;

use rt::hw::{self, PciDev};
use rt::println;
use rt::scheme::{Server, Tree};

rt::entry!(main);

const INTEL: u16 = 0x8086;
const CLASS_DISPLAY: u8 = 0x03;
const MMIO_BAR: usize = 0;
const APERTURE_BAR: usize = 2;
const DISPLAY_GENS: core::ops::RangeInclusive<u8> = 9..=12;

fn report(dev: &PciDev) -> String {
    let mut s = format!("karta: Intel {:04x}:{:04x} rev {} @ {}\n", dev.vendor, dev.device, dev.revision, dev.location());
    let Some(platform) = platform::identify(dev.device) else {
        s.push_str("platforma: nieznana — dodaj identyfikator do intel-gpu/src/platform.rs\n");
        return s;
    };
    s.push_str(&format!("platforma: {} (Gen{})\n", platform.name, platform.generation.0));
    s.push_str(&format!("GTTMMADR: {} KiB, aperture: {} MiB\n", dev.bar_size[MMIO_BAR] / 1024, dev.bar_size[APERTURE_BAR] >> 20));
    if !DISPLAY_GENS.contains(&platform.generation.0) {
        s.push_str("rejestry wyświetlania: ta generacja nie jest jeszcze opisana\n");
        return s;
    }
    dev.enable(true, false, false);
    match dev.map(MMIO_BAR) {
        Some(mmio) => s.push_str(&display::describe(&display::pipes(&mmio, platform.pipes), &display::ports(&mmio))),
        None => s.push_str("nie udało się zmapować GTTMMADR\n"),
    }
    s.push_str("szkielet: brak GMBUS/AUX (EDID), DPLL, trenowania łącza i GuC/GT — obraz nadal przez framebuffer GOP\n");
    s
}

fn main() {
    let mut tree = Tree::default();
    let mut list = String::new();
    for (i, dev) in hw::pci_devices().iter().filter(|d| d.vendor == INTEL && d.class == CLASS_DISPLAY).enumerate() {
        let r = report(dev);
        for line in r.lines().take(2) {
            println!("[intel-gpu] {line}");
        }
        list.push_str(&format!("card{i}\n"));
        tree.set(&format!("card{i}"), r);
    }
    if list.is_empty() {
        return;
    }
    tree.set("cards", list);
    let mut server = Server::default();
    if server.register("intelgpu").is_ok() {
        server.serve(&mut [("intelgpu", &mut tree)]);
    }
}
