#![no_std]
#![no_main]

extern crate alloc;

mod apps;
mod axolotl;
mod config;
mod ctl;
mod desk;
mod icons;
mod input;
mod shell;
mod storage;
mod theme;
mod ui;
mod wallpaper;

use rt::println;
use rt::time::now_ms;
use wire::Conn;

use crate::config::{CONFIG_PATH, Config, SETTINGS_PATH};
use crate::desk::Desk;
use crate::storage::Storage;

rt::entry!(main);

static REGULAR: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Medium.ttf");
static BOLD: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Bold.ttf");
static MONO: &[u8] = include_bytes!("../../assets/fonts/NotoSansMono-Regular.ttf");
static MONO_BOLD: &[u8] = include_bytes!("../../assets/fonts/NotoSansMono-Bold.ttf");

fn main() {
    vise::text::install(REGULAR, MEDIUM, BOLD);
    vise::text::install_mono(MONO, MONO_BOLD);
    if !term::pty::init("pty") {
        println!("[loomde] nie można utworzyć schematu pty");
    }
    if !ctl::init() {
        println!("[loomde] nie można utworzyć schematu loom");
    }
    let storage = Storage::probe();
    let sources: alloc::vec::Vec<(&str, alloc::string::String)> =
        [CONFIG_PATH, SETTINGS_PATH].into_iter().filter_map(|p| rt::fs::read_to_string(p).ok().map(|t| (p, t))).collect();
    let config = Config::load(&sources);
    for e in &config.errors {
        println!("[loomde] {}", e);
    }
    let Some(conn) = Conn::connect(true) else {
        println!("[loomde] brak kompozytora");
        return;
    };
    println!("[loomde] {}x{}, dysk: {} {}, konfiguracja: {}", conn.width, conn.height, storage.model, storage.fs_name(), config.source);
    let Some(mut desk) = Desk::new(conn, storage, config, now_ms()) else {
        println!("[loomde] nie można utworzyć powierzchni");
        return;
    };
    loop {
        let now = now_ms();
        let wait = desk.next_wake(now).saturating_sub(now).max(1);
        let events = desk.wait(wait);
        desk.handle(events, now_ms());
        desk.frame(now_ms());
    }
}
