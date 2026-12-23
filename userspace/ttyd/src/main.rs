#![no_std]
#![no_main]

extern crate alloc;

mod config;
mod console;

use alloc::vec::Vec;

use rt::dev::{INPUT_KEY, INPUT_REL, INPUT_VT, InputEvent, VT_FIRST, input_read, vt_active, vt_allow, vt_bind, vt_switch};
use rt::gpu::GpuClient;
use rt::println;
use rt::time::now_ms;
use term::keys::{Key, Keyboard, encode};
use term::pty;
use term::render::{Renderer, View};

use crate::config::Config;
use crate::console::Console;

rt::entry!(main);

static MONO: &[u8] = include_bytes!("../../assets/fonts/NotoSansMono-Regular.ttf");
static MONO_BOLD: &[u8] = include_bytes!("../../assets/fonts/NotoSansMono-Bold.ttf");

const IDLE_MS: u64 = 1000;

struct Ttyd {
    gpu: GpuClient,
    renderer: Renderer,
    kb: Keyboard,
    config: Config,
    consoles: Vec<Option<Console>>,
    active: Option<usize>,
}

impl Ttyd {
    fn console(&mut self) -> Option<&mut Console> {
        self.consoles.get_mut(self.active?)?.as_mut()
    }

    fn activate(&mut self, vt: usize) {
        let index = vt.checked_sub(VT_FIRST).filter(|&i| i < self.consoles.len());
        self.active = index;
        let Some(i) = index else { return };
        let (cols, rows) = self.renderer.grid();
        let console = self.consoles[i].get_or_insert_with(|| Console::new(vt, cols, rows, &self.config.login));
        console.ensure_session();
        self.renderer.invalidate();
    }

    fn event(&mut self, ev: &InputEvent, now: u64) {
        match ev.kind {
            INPUT_VT if ev.value != 0 => self.activate(ev.code as usize),
            INPUT_VT => {
                self.kb.reset();
                self.active = None;
            }
            INPUT_KEY => {
                let k = self.kb.press(ev.code, ev.value != 0, now);
                if k.pressed {
                    self.key(&k);
                }
            }
            INPUT_REL if ev.code == 2 => {
                if let Some(c) = self.console() {
                    c.scroll_by(ev.value as isize * 3);
                }
            }
            _ => {}
        }
    }

    fn key(&mut self, k: &term::keys::KeyEvent) {
        let Some(c) = self.console() else { return };
        if k.mods.shift && matches!(k.key, Key::PageUp | Key::PageDown) {
            let page = c.screen.rows as isize - 1;
            c.scroll_by(if k.key == Key::PageUp { page } else { -page });
            return;
        }
        if let Some(bytes) = encode(k, c.screen.app_cursor) {
            c.send(&bytes);
        }
    }

    fn frame(&mut self) {
        let Some(i) = self.active else { return };
        let Some(c) = self.consoles[i].as_mut() else { return };
        let view = View { screen: &c.screen, scroll: c.scroll, selection: None, changed: c.dirty };
        let stride = self.gpu.width;
        if let Some((y, h)) = self.renderer.draw(view, self.gpu.buffer(), stride) {
            self.gpu.present(0, y, self.gpu.width, h);
        }
        c.dirty = false;
    }
}

fn main() {
    vise::text::install(MONO, MONO, MONO_BOLD);
    vise::text::install_mono(MONO, MONO_BOLD);
    let config = Config::load();
    if !vt_bind(config.text_mask()) || !vt_allow(config.allowed_mask()) {
        println!("[ttyd] brak uprawnień do konsol");
        return;
    }
    if !pty::init("tty") {
        println!("[ttyd] nie można utworzyć schematu tty");
        return;
    }
    let Some(gpu) = GpuClient::connect_vt(config.text_mask()) else {
        println!("[ttyd] brak vgpu");
        return;
    };
    let renderer = Renderer::new(gpu.width, gpu.height, config.font_size);
    let (cols, rows) = renderer.grid();
    println!("[ttyd] konsole: {}, start: tty{}, {}x{}", config.consoles, config.start, cols, rows);
    let consoles = (0..config.consoles).map(|_| None).collect();
    vt_switch(config.start);
    let mut ttyd = Ttyd { gpu, renderer, kb: Keyboard::new(), config, consoles, active: None };
    ttyd.activate(vt_active());
    let mut events = [InputEvent::default(); 64];
    loop {
        let now = now_ms();
        let deadline = [pty::next_deadline(now), ttyd.kb.next_deadline()].into_iter().flatten().min().unwrap_or(now + IDLE_MS);
        let wait = deadline.saturating_sub(now).max(1);
        let n = input_read(&mut events, wait * 1_000_000);
        let now = now_ms();
        for ev in &events[..n] {
            ttyd.event(ev, now);
        }
        if let Some(k) = ttyd.kb.tick(now) {
            ttyd.key(&k);
        }
        pty::pump(now);
        for c in ttyd.consoles.iter_mut().flatten() {
            c.poll();
        }
        ttyd.frame();
    }
}
