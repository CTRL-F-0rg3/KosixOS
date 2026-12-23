#![no_std]
#![no_main]

extern crate alloc;

mod window;

use alloc::string::String;
use alloc::vec::Vec;

use rt::ipc::{Endpoint, Msg};
use rt::println;
use rt::time::now_ms;
use term::pty;
use wire::{Conn, Event};

use crate::window::{Command, Window};

rt::entry!(main);

static MONO: &[u8] = include_bytes!("../../../assets/fonts/NotoSansMono-Regular.ttf");
static MONO_BOLD: &[u8] = include_bytes!("../../../assets/fonts/NotoSansMono-Bold.ttf");

const IDLE_MS: u64 = 500;
const BIND_NEW_WINDOW: u64 = 1;
const USAGE_ENTER: u16 = 0x28;
const USAGE_T: u16 = 0x17;
const INSTANCE: &str = "kterm";
const RQ_NEW_WINDOW: u64 = 1;
const COMMAND_BYTES: usize = 40;

struct Kterm {
    conn: Conn,
    windows: Vec<Window>,
    clipboard: String,
}

impl Kterm {
    fn open_window(&mut self, command: Option<&str>) {
        let w = (self.conn.width as i32 * 3 / 5).clamp(320, 1100);
        let h = (self.conn.height as i32 * 3 / 5).clamp(200, 700);
        match Window::open(&self.conn, w, h, command) {
            Some(window) => self.windows.push(window),
            None => println!("[kterm] kompozytor odmówił utworzenia okna"),
        }
    }

    fn window(&mut self, surface: u64) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.surface.id == surface)
    }

    fn close_window(&mut self, surface: u64) {
        if let Some(i) = self.windows.iter().position(|w| w.surface.id == surface) {
            self.windows.remove(i).close(&self.conn);
        }
    }

    fn run(&mut self, surface: u64, command: Command) {
        match command {
            Command::None => {}
            Command::NewWindow => self.open_window(None),
            Command::Copy(text) => self.clipboard = text,
            Command::Paste => {
                let text = self.clipboard.replace('\n', "\r");
                if let Some(w) = self.window(surface) {
                    w.send(text.as_bytes());
                }
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Configure { surface, w, h, .. } => {
                if let Some(window) = self.window(surface) {
                    window.configure(w, h);
                }
            }
            Event::Key { surface, key } => {
                let command = self.window(surface).map_or(Command::None, |w| w.key(&key));
                self.run(surface, command);
            }
            Event::Pointer { surface, ev } => {
                let command = self.window(surface).map_or(Command::None, |w| w.pointer(ev));
                self.run(surface, command);
            }
            Event::Close { surface } => self.close_window(surface),
            Event::Bind(BIND_NEW_WINDOW) => self.open_window(None),
            _ => {}
        }
    }

    fn update(&mut self) {
        for window in self.windows.iter_mut() {
            window.poll(&self.conn);
            window.render(&self.conn);
        }
    }
}

const SESSION: &str = "/etc/sys/session";
const USER_SESSION: &str = ".config/session";

/// Starts the programs listed system-wide in /etc/sys/session and then the
/// user's own ~/.config/session.
fn autostart() {
    let env = rt::env::block();
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    let mut lists = alloc::vec![String::from(SESSION)];
    if let Some(home) = rt::env::var("HOME") {
        lists.push(alloc::format!("{home}/{USER_SESSION}"));
    }
    for list in lists {
        let Ok(text) = rt::fs::read_to_string(&list) else { continue };
        for path in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let started = rt::fs::read(path).ok().and_then(|image| rt::proc::spawn(&image, &[path], &env, None).ok());
            if started.is_none() {
                println!("[kterm] nie można uruchomić {path} z {list}");
            }
        }
    }
}

/// `kterm -e program args…` runs one command in the new window.
fn command_arg() -> Option<String> {
    let args = rt::env::args();
    (args.get(1).map(String::as_str) == Some("-e") && args.len() > 2).then(|| args[2..].join(" "))
}

/// A command for a running kterm travels in the message registers: its
/// length first, then up to COMMAND_BYTES bytes.
fn pack_command(command: &str) -> Option<[u64; 6]> {
    let bytes = command.as_bytes();
    if bytes.len() > COMMAND_BYTES {
        return None;
    }
    let mut regs = [0u64; 6];
    regs[0] = bytes.len() as u64;
    for (i, chunk) in bytes.chunks(8).enumerate() {
        let mut word = [0u8; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        regs[1 + i] = u64::from_le_bytes(word);
    }
    Some(regs)
}

fn unpack_command(regs: &[u64; 6]) -> Option<String> {
    let len = (regs[0] as usize).min(COMMAND_BYTES);
    if len == 0 {
        return None;
    }
    let bytes: Vec<u8> = regs[1..].iter().flat_map(|r| r.to_le_bytes()).take(len).collect();
    String::from_utf8(bytes).ok()
}

fn main() {
    let command = command_arg();
    if let Some(running) = Endpoint::lookup(INSTANCE) {
        let regs = command.as_deref().and_then(pack_command).unwrap_or_default();
        running.send(&Msg::new(RQ_NEW_WINDOW, &regs));
        return;
    }
    let Ok(instance) = Endpoint::create(INSTANCE) else { return };
    vise::text::install(MONO, MONO, MONO_BOLD);
    vise::text::install_mono(MONO, MONO_BOLD);
    vise::text::install_fallback(rt::i18n::cjk_font);
    if !pty::init("pty") {
        println!("[kterm] nie można utworzyć schematu pty");
        return;
    }
    let Some(conn) = Conn::connect(false) else {
        println!("[kterm] brak kompozytora");
        return;
    };
    conn.bind(BIND_NEW_WINDOW, wire::MOD_LOGO, USAGE_ENTER);
    conn.bind(BIND_NEW_WINDOW, wire::MOD_LOGO, USAGE_T);
    let mut kterm = Kterm { conn, windows: Vec::new(), clipboard: String::new() };
    kterm.open_window(command.as_deref());
    autostart();
    loop {
        let now = now_ms();
        let wait = pty::next_deadline(now).map_or(IDLE_MS, |d| d.saturating_sub(now)).clamp(1, IDLE_MS);
        for event in kterm.conn.wait(wait) {
            kterm.handle(event);
        }
        while let Some(m) = instance.try_recv() {
            if m.label == RQ_NEW_WINDOW {
                kterm.open_window(unpack_command(&m.regs).as_deref());
            }
        }
        pty::pump(now_ms());
        kterm.update();
    }
}
