#![no_std]
#![no_main]

extern crate alloc;

mod report;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use display::edid;
use rt::hw::{self, Mmio, PciDev};
use rt::println;
use rt::scheme::{Server, Tree};

rt::entry!(main);

const CLASS_DISPLAY: u8 = 0x03;
const BOCHS_EDID: usize = 0x000;
const BOCHS_DISPI: usize = 0x500;
const DISPI_ID: usize = 0;
const DISPI_XRES: usize = 1;
const DISPI_YRES: usize = 2;
const DISPI_BPP: usize = 3;
const DISPI_ENABLE: usize = 4;
const DISPI_VRAM_64K: usize = 0xA;

pub struct Output {
    pub index: usize,
    pub connector: String,
    pub card: String,
    pub driver: &'static str,
    pub edid: Option<Vec<u8>>,
    pub current: Option<(u32, u32, u32)>,
    pub vram_kib: u32,
    pub notes: Vec<String>,
}

fn dispi(mmio: &Mmio, reg: usize) -> u16 {
    mmio.read16(BOCHS_DISPI + reg * 2)
}

fn bochs(dev: &PciDev, index: usize) -> Output {
    let mut out = Output {
        index,
        connector: format!("Virtual-{}", index + 1),
        card: format!("Bochs/QEMU stdvga {:04x}:{:04x} @ {}", dev.vendor, dev.device, dev.location()),
        driver: "bochs",
        edid: None,
        current: None,
        vram_kib: (dev.bar_size[0] / 1024) as u32,
        notes: Vec::new(),
    };
    dev.enable(true, false, false);
    let Some(mmio) = dev.map(2) else {
        out.notes.push(String::from("brak BAR2 (MMIO) — starsza karta, tylko porty VBE"));
        return out;
    };
    let id = dispi(&mmio, DISPI_ID);
    if (0xB0C0..=0xB0CF).contains(&id) {
        if dispi(&mmio, DISPI_ENABLE) & 1 != 0 {
            out.current = Some((dispi(&mmio, DISPI_XRES) as u32, dispi(&mmio, DISPI_YRES) as u32, dispi(&mmio, DISPI_BPP) as u32));
        }
        out.vram_kib = dispi(&mmio, DISPI_VRAM_64K) as u32 * 64;
        out.notes.push(format!("VBE DISPI 0x{id:04x}"));
    }
    let raw = mmio.bytes(BOCHS_EDID, 256);
    if raw[..8] == [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        let len = 128 * (1 + raw[126] as usize).min(2);
        out.edid = Some(raw[..len].to_vec());
    } else {
        out.notes.push(String::from("karta nie udostępnia EDID (QEMU: -device VGA,edid=on)"));
    }
    out
}

fn virtio_scanouts(dev: &PciDev) -> Option<u32> {
    let cfg = dev.virtio_cap(hw::VIRTIO_DEVICE_CFG)?;
    dev.enable(true, false, false);
    Some(dev.map(cfg.bar)?.read32(cfg.offset + 8))
}

fn virtio(dev: &PciDev, index: usize) -> Output {
    let mut notes = Vec::new();
    match virtio_scanouts(dev) {
        Some(n) => notes.push(format!("{n} wyjść (scanout) według konfiguracji urządzenia")),
        None => notes.push(String::from("nie odczytano konfiguracji virtio")),
    }
    notes.push(String::from("szkielet: brak kolejek virtqueue, EDID przez VIRTIO_GPU_CMD_GET_EDID niezaimplementowany"));
    Output { index, connector: format!("Virtual-{}", index + 1), card: format!("virtio-gpu @ {}", dev.location()), driver: "virtio-gpu (szkielet)", edid: None, current: None, vram_kib: 0, notes }
}

fn native(dev: &PciDev, index: usize, vendor: &'static str, driver: &'static str) -> Output {
    Output {
        index,
        connector: String::from("nieznany"),
        card: format!("{vendor} {:04x}:{:04x} @ {}", dev.vendor, dev.device, dev.location()),
        driver,
        edid: None,
        current: None,
        vram_kib: 0,
        notes: alloc::vec![format!("sterownik natywny: userspace/{driver} (szkielet) — wyjścia HDMI/DP przez AUX/GMBUS jeszcze nieobsługiwane")],
    }
}

fn probe() -> Vec<Output> {
    let mut outs = Vec::new();
    for dev in hw::pci_devices().iter().filter(|d| d.class == CLASS_DISPLAY) {
        let i = outs.len();
        let out = match (dev.vendor, dev.device) {
            (0x1234, 0x1111) => bochs(dev, i),
            (0x1af4, 0x1050) => virtio(dev, i),
            (0x8086, _) => native(dev, i, "Intel", "intel-gpu"),
            (0x1002, _) => native(dev, i, "AMD", "amd-gpu"),
            (v, d) => Output {
                index: i,
                connector: String::from("nieznany"),
                card: format!("{v:04x}:{d:04x} @ {}", dev.location()),
                driver: "framebuffer",
                edid: None,
                current: None,
                vram_kib: 0,
                notes: alloc::vec![String::from("brak sterownika — obraz przez framebuffer z bootloadera")],
            },
        };
        outs.push(out);
    }
    outs
}

fn main() {
    let outputs = probe();
    let mut tree = Tree::default();
    let mut summary = String::new();
    for o in outputs.iter() {
        let parsed = o.edid.as_deref().map(edid::parse);
        let line = report::summary(o, parsed.as_ref().and_then(|p| p.as_ref().ok()));
        println!("[displayd] {line}");
        summary.push_str(&line);
        summary.push('\n');
        tree.set(&format!("{}.info", o.index), report::info(o, parsed.as_ref()));
        if let Some(Ok(e)) = parsed.as_ref() {
            tree.set(&format!("{}.modes", o.index), report::modes(e));
        }
        if let Some(raw) = &o.edid {
            tree.set(&format!("{}.edid", o.index), raw.clone());
        }
    }
    if outputs.is_empty() {
        summary.push_str("brak kontrolerów wyświetlania PCI\n");
        println!("[displayd] brak kontrolerów wyświetlania PCI");
    }
    tree.set("outputs", summary);
    let mut server = Server::default();
    if server.register("display").is_err() {
        println!("[displayd] schemat display jest zajęty");
        return;
    }
    server.serve(&mut [("display", &mut tree)]);
}
