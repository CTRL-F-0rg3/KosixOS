#![no_std]
#![no_main]

//! intel-gen7: driver for Intel Gen5–Gen7.5 integrated graphics (Ironlake,
//! Sandy Bridge, Ivy Bridge — e.g. HD 2500 of the i5-3470 — Haswell and
//! Bay Trail). It reports the ports and monitors and, on Sandy Bridge to
//! Haswell, copies vgpu's frames to the screen with the blitter engine.

extern crate alloc;

mod blt;
mod outputs;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use intel_gfx::card::{self, Card};
use intel_gfx::connector;
use intel_gfx::plane;
use intel_gfx::platform::{Family, Platform};
use rt::println;

rt::entry!(main);

const NAME: &str = "intel-gen7";

fn handles(p: &Platform) -> bool {
    matches!(
        p.family,
        Family::Ironlake | Family::SandyBridge | Family::IvyBridge | Family::Haswell | Family::ValleyView
    )
}

fn has_blitter(p: &Platform) -> bool {
    matches!(p.family, Family::SandyBridge | Family::IvyBridge | Family::Haswell)
}

fn bring_up(c: &Card, report: &mut String) -> Option<blt::Blitter> {
    let Some(mmio) = c.map() else {
        report.push_str("nie udało się zmapować GTTMMADR\n");
        return None;
    };
    let connectors = outputs::detect(mmio, &c.platform);
    for k in connectors.iter().filter(|k| k.connected) {
        println!("[{NAME}] {}: monitor {} ({})", k.name, k.monitor_name().unwrap_or_default(), k.via);
    }
    report.push_str(&connector::describe(&connectors));
    let outs = plane::scanouts(mmio, &c.platform);
    report.push_str(&plane::describe(&outs));
    if !has_blitter(&c.platform) {
        report.push_str("akceleracja: brak (obraz przez CPU w vgpu)\n");
        return None;
    }
    let targets: Vec<_> = outs.into_iter().filter(|o| o.linear).collect();
    if targets.is_empty() {
        report.push_str("akceleracja: brak liniowego bufora ekranu\n");
        return None;
    }
    match blt::Blitter::new(&c.dev, &c.platform, mmio, targets) {
        Ok(b) => {
            println!("[{NAME}] blitter (BCS) działa, test kopiowania przeszedł");
            report.push_str("akceleracja: blitter BCS (XY_SRC_COPY_BLT)\n");
            Some(b)
        }
        Err(e) => {
            println!("[{NAME}] blitter niedostępny: {e:?}");
            report.push_str(&format!("akceleracja: brak ({e:?})\n"));
            None
        }
    }
}

fn main() {
    let cards = card::find(handles);
    if cards.is_empty() {
        println!("[{NAME}] brak karty Gen5–Gen7.5");
        return;
    }
    let mut accel = None;
    let mut reports = Vec::new();
    for c in &cards {
        println!("[{NAME}] {} ({:04x}) @ {}", c.platform.name, c.dev.device, c.dev.location());
        let mut r = c.header(NAME);
        let b = bring_up(c, &mut r);
        if accel.is_none() {
            accel = b;
        }
        reports.push(r);
    }
    let accel = accel.as_mut().map(|b| b as &mut dyn intel_gfx::server::Accel);
    intel_gfx::server::serve("intelgpu", intel_gfx::server::tree(&reports), accel);
}
