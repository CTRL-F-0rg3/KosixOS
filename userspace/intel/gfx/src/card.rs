//! Finding the Intel display device a driver is responsible for.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::hw::{self, Mmio, PciDev};

use crate::platform::{self, Platform};

pub const INTEL: u16 = 0x8086;
pub const CLASS_DISPLAY: u8 = 0x03;
pub const MMIO_BAR: usize = 0;
pub const APERTURE_BAR: usize = 2;

pub struct Card {
    pub dev: PciDev,
    pub platform: Platform,
}

impl Card {
    /// Memory decoding and bus mastering on, BAR0 (GTTMMADR) mapped for the
    /// life of the driver.
    pub fn map(&self) -> Option<&'static Mmio> {
        self.dev.enable(true, false, true);
        self.dev.map(MMIO_BAR).map(|m| &*Box::leak(Box::new(m)))
    }

    /// First lines of the `intelgpu:/cardN` report.
    pub fn header(&self, driver: &str) -> String {
        let d = &self.dev;
        let p = &self.platform;
        format!(
            "karta: Intel {:04x}:{:04x} rev {} @ {}\nplatforma: {} (Gen{}, {})\nsterownik: {driver}\nGTTMMADR: {} KiB, {}: {} MiB\n",
            d.vendor,
            d.device,
            d.revision,
            d.location(),
            p.name,
            p.generation,
            if p.discrete { "karta dedykowana" } else { "zintegrowana" },
            d.bar_size[MMIO_BAR] / 1024,
            if p.discrete { "VRAM (BAR2)" } else { "aperture" },
            d.bar_size[APERTURE_BAR] >> 20
        )
    }
}

/// Intel display devices whose platform `accept` takes. A driver started by
/// the driver manager gets the devices it matched as `bb:ss.f` arguments;
/// with arguments only those count.
pub fn find(accept: impl Fn(&Platform) -> bool) -> Vec<Card> {
    let wanted: Vec<String> = rt::env::args().iter().skip(1).cloned().collect();
    hw::pci_devices()
        .into_iter()
        .filter(|d| d.vendor == INTEL && d.class == CLASS_DISPLAY)
        .filter(|d| wanted.is_empty() || wanted.iter().any(|w| *w == d.location()))
        .filter_map(|dev| platform::identify(dev.device).map(|platform| Card { dev, platform }))
        .filter(|c| accept(&c.platform))
        .collect()
}
