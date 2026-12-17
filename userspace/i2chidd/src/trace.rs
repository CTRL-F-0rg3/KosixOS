//! Ring buffers the `i2c:` debug scheme serves: the driver's own log, raw
//! input reports, decoded touch frames and the pointer events sent on.

use alloc::collections::VecDeque;
use alloc::string::String;
use core::cell::UnsafeCell;
use core::fmt::Write;

use rt::dev::{INPUT_BTN, INPUT_GESTURE, INPUT_REL};

pub struct Ring {
    lines: VecDeque<(u64, String)>,
    next: u64,
    cap: usize,
}

impl Ring {
    const fn new(cap: usize) -> Ring {
        Ring { lines: VecDeque::new(), next: 1, cap }
    }

    pub fn push(&mut self, line: String) {
        if self.lines.len() == self.cap {
            self.lines.pop_front();
        }
        self.lines.push_back((self.next, line));
        self.next += 1;
    }

    /// Every line still held, each prefixed with its sequence number, so a
    /// reader can poll and print only what it has not seen yet.
    pub fn dump(&self) -> String {
        let mut out = String::new();
        for (seq, line) in &self.lines {
            let _ = writeln!(out, "{seq} {line}");
        }
        out
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for (_, line) in &self.lines {
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    pub fn count(&self) -> u64 {
        self.next - 1
    }
}

pub struct Rings {
    pub log: Ring,
    pub raw: Ring,
    pub frames: Ring,
    pub events: Ring,
}

struct Global(UnsafeCell<Rings>);

unsafe impl Sync for Global {}

static RINGS: Global = Global(UnsafeCell::new(Rings {
    log: Ring::new(400),
    raw: Ring::new(200),
    frames: Ring::new(200),
    events: Ring::new(300),
}));

/// The daemon is single threaded, so one mutable reference at a time.
#[allow(clippy::mut_from_ref)]
pub fn rings() -> &'static mut Rings {
    unsafe { &mut *RINGS.0.get() }
}

fn stamp() -> String {
    let ms = rt::time::now_ms();
    alloc::format!("{:>5}.{:03}", ms / 1000, ms % 1000)
}

pub fn log(line: String) {
    rt::println!("[i2chidd] {line}");
    rings().log.push(alloc::format!("{} {line}", stamp()));
}

/// Only kept in the ring: too chatty for the kernel log.
pub fn detail(line: String) {
    rings().log.push(alloc::format!("{} {line}", stamp()));
}

#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => { $crate::trace::log(alloc::format!($($arg)*)) };
}

#[macro_export]
macro_rules! detail {
    ($($arg:tt)*) => { $crate::trace::detail(alloc::format!($($arg)*)) };
}

pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn raw(device: usize, report: &[u8]) {
    rings().raw.push(alloc::format!("{} d{device} [{}] {}", stamp(), report.len(), hex(report)));
}

pub fn frame(line: String) {
    rings().frames.push(alloc::format!("{} {line}", stamp()));
}

/// Sends a pointer event on to the input layer and records it.
pub fn input(kind: u8, code: u16, value: i32) {
    let delivered = rt::hw::input_push(kind, code, value);
    let what = match (kind, code) {
        (INPUT_REL, 0) => "dx",
        (INPUT_REL, 1) => "dy",
        (INPUT_REL, 2) => "wheel",
        (INPUT_REL, 3) => "hwheel",
        (INPUT_GESTURE, 0) => "swipe-left",
        (INPUT_GESTURE, 1) => "swipe-right",
        (INPUT_GESTURE, 2) => "swipe-up",
        (INPUT_GESTURE, 3) => "swipe-down",
        (INPUT_BTN, 0) => "left",
        (INPUT_BTN, 1) => "right",
        (INPUT_BTN, 2) => "middle",
        _ => "?",
    };
    let lost = if delivered { "" } else { " (odrzucone przez jądro)" };
    rings().events.push(alloc::format!("{} {what} {value}{lost}", stamp()));
}
