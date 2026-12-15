use rt::hw::{inb, outb};
use rt::time::now_ms;

const DATA: u16 = 0x60;
const STATUS: u16 = 0x64;
const COMMAND: u16 = 0x64;

const ST_OUTPUT: u8 = 1 << 0;
const ST_INPUT: u8 = 1 << 1;
const ST_AUX: u8 = 1 << 5;

const CMD_READ_CONFIG: u8 = 0x20;
const CMD_WRITE_CONFIG: u8 = 0x60;
const CMD_DISABLE_AUX: u8 = 0xA7;
const CMD_ENABLE_AUX: u8 = 0xA8;
const CMD_TEST_AUX: u8 = 0xA9;
const CMD_SELF_TEST: u8 = 0xAA;
const CMD_TEST_KBD: u8 = 0xAB;
const CMD_DISABLE_KBD: u8 = 0xAD;
const CMD_ENABLE_KBD: u8 = 0xAE;
const CMD_WRITE_AUX: u8 = 0xD4;

const CFG_KBD_IRQ: u8 = 1 << 0;
const CFG_AUX_IRQ: u8 = 1 << 1;
const CFG_KBD_CLOCK_OFF: u8 = 1 << 4;
const CFG_AUX_CLOCK_OFF: u8 = 1 << 5;
const CFG_TRANSLATE: u8 = 1 << 6;

pub const ACK: u8 = 0xFA;
const RESEND: u8 = 0xFE;
const SPIN: usize = 100_000;

pub struct Controller {
    pub keyboard: bool,
    pub mouse: bool,
    pub report: alloc::string::String,
}

fn wait_input() -> bool {
    (0..SPIN).any(|_| inb(STATUS) & ST_INPUT == 0)
}

fn wait_output() -> bool {
    (0..SPIN).any(|_| inb(STATUS) & ST_OUTPUT != 0)
}

fn command(cmd: u8) {
    if wait_input() {
        outb(COMMAND, cmd);
    }
}

fn write_data(v: u8) {
    if wait_input() {
        outb(DATA, v);
    }
}

pub fn read() -> Option<u8> {
    wait_output().then(|| inb(DATA))
}

pub fn read_within(ms: u64) -> Option<u8> {
    let deadline = now_ms() + ms;
    while now_ms() < deadline {
        if inb(STATUS) & ST_OUTPUT != 0 {
            return Some(inb(DATA));
        }
        rt::sys::yield_now();
    }
    None
}

fn flush() {
    for _ in 0..64 {
        if inb(STATUS) & ST_OUTPUT == 0 {
            return;
        }
        inb(DATA);
    }
}

fn query(cmd: u8) -> Option<u8> {
    command(cmd);
    read()
}

impl Controller {
    pub fn init() -> Option<Controller> {
        if inb(STATUS) == 0xFF {
            return None;
        }
        command(CMD_DISABLE_KBD);
        command(CMD_DISABLE_AUX);
        flush();
        let mut cfg = query(CMD_READ_CONFIG)?;
        cfg &= !(CFG_KBD_IRQ | CFG_AUX_IRQ);
        cfg |= CFG_TRANSLATE;
        command(CMD_WRITE_CONFIG);
        write_data(cfg);
        if query(CMD_SELF_TEST) != Some(0x55) {
            return None;
        }
        command(CMD_WRITE_CONFIG);
        write_data(cfg);
        let dual = cfg & CFG_AUX_CLOCK_OFF != 0 && {
            command(CMD_ENABLE_AUX);
            let on = query(CMD_READ_CONFIG).is_some_and(|c| c & CFG_AUX_CLOCK_OFF == 0);
            command(CMD_DISABLE_AUX);
            on
        };
        let keyboard = query(CMD_TEST_KBD) == Some(0);
        let aux_port_passed = query(CMD_TEST_AUX) == Some(0);
        let mouse = dual || cfg & CFG_AUX_CLOCK_OFF == 0 || aux_port_passed;
        if keyboard {
            command(CMD_ENABLE_KBD);
        }
        if mouse {
            command(CMD_ENABLE_AUX);
        }
        flush();
        let report = alloc::format!("config {cfg:02x}, dwa porty {dual}, test aux {aux_port_passed}, test klawiatury {keyboard}");
        let mut ctl = Controller { keyboard, mouse, report };
        if keyboard && ctl.send(false, 0xF4) != Some(ACK) {
            ctl.keyboard = false;
        }
        Some(ctl)
    }

    pub fn send(&self, aux: bool, v: u8) -> Option<u8> {
        for _ in 0..3 {
            if aux {
                command(CMD_WRITE_AUX);
            }
            write_data(v);
            match read() {
                Some(RESEND) => continue,
                r => return r,
            }
        }
        None
    }

    pub fn enable_irqs(&self, kbd: bool, aux: bool) {
        let Some(mut cfg) = query(CMD_READ_CONFIG) else { return };
        cfg &= !(CFG_KBD_CLOCK_OFF | CFG_AUX_CLOCK_OFF | CFG_KBD_IRQ | CFG_AUX_IRQ);
        if kbd {
            cfg |= CFG_KBD_IRQ;
        }
        if aux {
            cfg |= CFG_AUX_IRQ;
        }
        command(CMD_WRITE_CONFIG);
        write_data(cfg);
    }

    pub fn poll(&self) -> Option<(u8, bool)> {
        let st = inb(STATUS);
        if st & ST_OUTPUT == 0 {
            return None;
        }
        Some((inb(DATA), st & ST_AUX != 0))
    }
}
