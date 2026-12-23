#![no_std]
#![no_main]

extern crate alloc;

mod chrome;
mod comp;
mod cursor;
mod input;
mod wm;

use rt::dev::{InputEvent, input_read};
use rt::gpu::GpuClient;
use rt::ipc::Endpoint;
use rt::println;
use rt::time::now_ms;

use crate::comp::Comp;

rt::entry!(main);

static REGULAR: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Medium.ttf");
static BOLD: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");

fn main() {
    vise::text::install(REGULAR, MEDIUM, BOLD);
    vise::text::install_fallback(rt::i18n::cjk_font);
    let Ok(ep) = Endpoint::create(wire::ENDPOINT) else {
        println!("[loom] endpoint wire jest zajęty");
        return;
    };
    let gpu = GpuClient::connect().expect("vgpu");
    println!("[loom] kompozytor {}x{}", gpu.width, gpu.height);
    let mut comp = Comp::new(gpu, ep);
    let mut events = [InputEvent::default(); 64];
    loop {
        let now = now_ms();
        comp.serve(now);
        let wait = comp.next_wake(now).saturating_sub(now);
        let n = input_read(&mut events, if wait == 0 { 0 } else { wait * 1_000_000 });
        let now = now_ms();
        comp.serve(now);
        comp.feed(&events[..n], now);
        comp.frame(now);
    }
}
