#![no_std]
#![no_main]

extern crate alloc;

mod apps;
mod axolotl;
mod chrome;
mod config;
mod icons;
mod input;
mod loom;
mod shell;
mod storage;
mod theme;
mod ui;
mod wallpaper;
mod wm;

use rt::dev::{InputEvent, input_read};
use rt::gpu::GpuClient;
use rt::println;
use rt::time::now_ms;

use crate::config::{CONFIG_PATH, Config, SETTINGS_PATH};
use crate::loom::Loom;
use crate::storage::Storage;

rt::entry!(main);

static REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../assets/fonts/NotoSans-Medium.ttf");
static BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");

fn main() {
    vise::text::install(REGULAR, MEDIUM, BOLD);
    let storage = Storage::probe();
    let sources: alloc::vec::Vec<(&str, alloc::string::String)> =
        [CONFIG_PATH, SETTINGS_PATH].into_iter().filter_map(|p| rt::fs::read_to_string(p).ok().map(|t| (p, t))).collect();
    let config = Config::load(&sources);
    for e in &config.errors {
        println!("[loom] {}", e);
    }
    let gpu = GpuClient::connect().expect("vgpu");
    println!("[loom] {}x{}, dysk: {} {}, konfiguracja: {}", gpu.width, gpu.height, storage.model, storage.fs_name(), config.source);
    let mut loom = Loom::new(gpu, storage, config, now_ms());
    let mut events = [InputEvent::default(); 64];
    loop {
        let now = now_ms();
        let wait = loom.next_wake(now).saturating_sub(now);
        let n = input_read(&mut events, if wait == 0 { 0 } else { wait * 1_000_000 });
        let now = now_ms();
        loom.feed(&events[..n], now);
        loom.frame(now);
    }
}
