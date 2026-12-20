#![no_std]
#![no_main]

extern crate alloc;

mod i8042;
mod keyboard;
mod mouse;
mod elantech;
mod synaptics;

use rt::hw;
use rt::println;

use i8042::Controller;
use keyboard::Keyboard;
use mouse::Mouse;
use elantech::Elantech;
use synaptics::Synaptics;

enum Pointer {
    Mouse(Mouse),
    Synaptics(Synaptics),
    Elantech(Elantech),
}

impl Pointer {
    fn feed(&mut self, byte: u8) {
        match self {
            Pointer::Mouse(m) => m.feed(byte),
            Pointer::Synaptics(s) => s.feed(byte),
            Pointer::Elantech(e) => e.feed(byte),
        }
    }
}

/// A touchpad protocol when the device speaks one, else a plain mouse.
fn init_pointer(ctl: &Controller) -> Result<Pointer, alloc::string::String> {
    Mouse::reset(ctl)?;
    if let Some(s) = Synaptics::init(ctl) {
        return Ok(Pointer::Synaptics(s));
    }
    Mouse::reset(ctl)?;
    if let Some(e) = Elantech::init(ctl) {
        return Ok(Pointer::Elantech(e));
    }
    Mouse::init(ctl).map(Pointer::Mouse)
}

rt::entry!(main);

const IRQ_KEYBOARD: u8 = 1;
const IRQ_MOUSE: u8 = 12;

fn main() {
    let Some(ctl) = Controller::init() else {
        println!("[ps2d] brak kontrolera i8042");
        return;
    };
    println!("[ps2d] i8042: {}", ctl.report);
    let mut mask = 0u32;
    if ctl.keyboard && hw::irq_claim(IRQ_KEYBOARD) {
        mask |= 1 << IRQ_KEYBOARD;
    }
    let mut mouse = None;
    if !ctl.mouse {
        println!("[ps2d] kontroler nie ma portu myszy (aux)");
    }
    if ctl.mouse {
        mouse = match init_pointer(&ctl) {
            Ok(m) => Some(m),
            Err(why) => {
                println!("[ps2d] mysz/gładzik PS/2 nie odpowiada: {why}");
                None
            }
        };
        if mouse.is_some() && hw::irq_claim(IRQ_MOUSE) {
            mask |= 1 << IRQ_MOUSE;
        }
    }
    if mask == 0 {
        println!("[ps2d] brak urządzeń PS/2 lub linie IRQ zajęte");
        return;
    }
    println!(
        "[ps2d] klawiatura {}, mysz {}",
        if mask & (1 << IRQ_KEYBOARD) != 0 { "tak" } else { "nie" },
        match &mouse {
            Some(Pointer::Synaptics(s)) => s.summary.as_str(),
            Some(Pointer::Elantech(e)) => e.summary.as_str(),
            Some(Pointer::Mouse(m)) if m.wheel => "z kółkiem",
            Some(_) => "tak",
            None => "nie",
        }
    );
    ctl.enable_irqs(mask & (1 << IRQ_KEYBOARD) != 0, mouse.is_some());
    let mut kbd = Keyboard::default();
    loop {
        hw::irq_wait(mask, u64::MAX);
        while let Some((byte, aux)) = ctl.poll() {
            match (aux, mouse.as_mut()) {
                (true, Some(m)) => m.feed(byte),
                (true, None) => {}
                (false, _) => kbd.feed(byte),
            }
        }
    }
}
