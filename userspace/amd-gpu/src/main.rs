#![no_std]
#![no_main]

extern crate alloc;

mod family;

use alloc::format;
use alloc::string::String;

use rt::hw::{self, PciDev};
use rt::println;
use rt::scheme::{Server, Tree};

rt::entry!(main);

const AMD: u16 = 0x1002;
const CLASS_DISPLAY: u8 = 0x03;
const VRAM_BAR: usize = 0;
const DOORBELL_BAR: usize = 2;
const MMIO_BAR_GCN: usize = 5;
const MMIO_BAR_LEGACY: usize = 2;

fn mmio_bar(dev: &PciDev) -> usize {
    if dev.bar_size[MMIO_BAR_GCN] > 0 && !dev.is_io(MMIO_BAR_GCN) { MMIO_BAR_GCN } else { MMIO_BAR_LEGACY }
}

fn report(dev: &PciDev) -> String {
    let mut s = format!("karta: AMD {:04x}:{:04x} rev {:02x} @ {}\n", dev.vendor, dev.device, dev.revision, dev.location());
    match family::identify(dev.device) {
        Some(f) => s.push_str(&format!("rodzina: {} ({})\n", f.name, f.arch)),
        None => s.push_str("rodzina: nieznana — dodaj identyfikator do amd-gpu/src/family.rs\n"),
    }
    let mmio = mmio_bar(dev);
    s.push_str(&format!("okno VRAM (BAR{VRAM_BAR}): {} MiB\n", dev.bar_size[VRAM_BAR] >> 20));
    if mmio == MMIO_BAR_GCN {
        s.push_str(&format!("doorbell (BAR{DOORBELL_BAR}): {} KiB\n", dev.bar_size[DOORBELL_BAR] / 1024));
    }
    s.push_str(&format!("rejestry (BAR{mmio}): {} KiB\n", dev.bar_size[mmio] / 1024));
    dev.enable(true, false, false);
    if dev.map(mmio).is_none() {
        s.push_str("nie udało się zmapować rejestrów\n");
    }
    s.push_str("szkielet: brak IP discovery, PSP/SMU, firmware DMCUB i DC (wyjścia HDMI/DP) — obraz nadal przez framebuffer GOP\n");
    s
}

fn main() {
    let mut tree = Tree::default();
    let mut list = String::new();
    for (i, dev) in hw::pci_devices().iter().filter(|d| d.vendor == AMD && d.class == CLASS_DISPLAY).enumerate() {
        let r = report(dev);
        for line in r.lines().take(2) {
            println!("[amd-gpu] {line}");
        }
        list.push_str(&format!("card{i}\n"));
        tree.set(&format!("card{i}"), r);
    }
    if list.is_empty() {
        return;
    }
    tree.set("cards", list);
    let mut server = Server::default();
    if server.register("amdgpu").is_ok() {
        server.serve(&mut [("amdgpu", &mut tree)]);
    }
}
