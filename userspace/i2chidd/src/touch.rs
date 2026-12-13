//! Turns HID reports into pointer events.
//!
//! Precision touchpads (Windows PTP: digitizer "Touch Pad" collection with
//! per-finger contacts) are driven in multi-touch mode with our own
//! gestures: one finger moves, two fingers scroll, taps click (1 = left,
//! 2 = right, 3 = middle), clicking the pad with two fingers is a right
//! click. Anything else that has a mouse collection is read as a mouse.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use rt::dev::{INPUT_BTN, INPUT_REL};
use rt::time;

use crate::hid::*;
use crate::trace;

const AXIS_X: u16 = 0;
const AXIS_Y: u16 = 1;
const AXIS_WHEEL: u16 = 2;
const BTN_LEFT: u16 = 0;
const BTN_RIGHT: u16 = 1;
const BTN_MIDDLE: u16 = 2;

/// Pointer travel for a swipe across the whole pad, in pixels.
const PAD_WIDTH_PX: i64 = 1100;
const TAP_MS: u64 = 180;

pub struct Mouse {
    id: u8,
    buttons: Vec<Field>,
    x: Field,
    y: Field,
    wheel: Option<Field>,
    pressed: u32,
}

impl Mouse {
    pub fn from(desc: &Descriptor) -> Option<Mouse> {
        let a = app(PAGE_DESKTOP, USAGE_MOUSE);
        let x = desc.find(Kind::Input, a, PAGE_DESKTOP, USAGE_X)?.clone();
        let y = desc.find(Kind::Input, a, PAGE_DESKTOP, USAGE_Y)?.clone();
        if !x.relative || x.report_id != y.report_id {
            return None;
        }
        let buttons = desc
            .fields
            .iter()
            .filter(|f| f.kind == Kind::Input && f.application == a && f.page == PAGE_BUTTON && (1..=3).contains(&f.usage))
            .cloned()
            .collect();
        let wheel = desc.find(Kind::Input, a, PAGE_DESKTOP, USAGE_WHEEL).cloned();
        Some(Mouse { id: x.report_id, buttons, x, y, wheel, pressed: 0 })
    }

    pub fn describe(&self) -> String {
        alloc::format!("mysz: raport {}, przyciski {}, kółko {}", self.id, self.buttons.len(), if self.wheel.is_some() { "tak" } else { "nie" })
    }

    pub fn report(&mut self, r: &[u8]) {
        if self.id != 0 && r.first() != Some(&self.id) {
            return;
        }
        let dx = self.x.extract(r).unwrap_or(0);
        let dy = self.y.extract(r).unwrap_or(0);
        if dx != 0 {
            trace::input(INPUT_REL, AXIS_X, dx);
        }
        if dy != 0 {
            trace::input(INPUT_REL, AXIS_Y, dy);
        }
        if let Some(w) = &self.wheel {
            let dz = w.extract(r).unwrap_or(0);
            if dz != 0 {
                trace::input(INPUT_REL, AXIS_WHEEL, dz);
            }
        }
        let mut now = 0u32;
        for b in &self.buttons {
            if b.extract(r).unwrap_or(0) != 0 {
                now |= 1 << (b.usage - 1);
            }
        }
        for i in 0..3u16 {
            if (now ^ self.pressed) & (1 << i) != 0 {
                trace::input(INPUT_BTN, i, ((now >> i) & 1) as i32);
            }
        }
        self.pressed = now;
    }
}

struct FingerFields {
    tip: Field,
    id: Option<Field>,
    confidence: Option<Field>,
    x: Field,
    y: Field,
}

#[derive(Clone, Copy)]
struct Contact {
    id: i32,
    x: i32,
    y: i32,
    seen: bool,
}

pub struct Touchpad {
    id: u8,
    fingers: Vec<FingerFields>,
    count: Option<Field>,
    button: Option<Field>,
    x_range: i64,
    y_range: i64,
    contacts: Vec<Contact>,
    expected: usize,
    // gesture state
    track: Option<(i32, i32, i32)>, // contact id, last x, last y
    scroll_last: Option<i32>,
    acc_x: i64,
    acc_y: i64,
    acc_scroll: i64,
    touch_start: u64,
    touch_max: usize,
    touch_moved: i64,
    clicked: bool,
    button_down: Option<u16>,
}

impl Touchpad {
    pub fn from(desc: &Descriptor) -> Option<Touchpad> {
        let a = app(PAGE_DIGITIZER, USAGE_TOUCHPAD);
        let input: Vec<&Field> = desc.fields.iter().filter(|f| f.kind == Kind::Input && f.application == a).collect();
        let mut groups: Vec<u32> = Vec::new();
        for f in &input {
            if f.is(PAGE_DIGITIZER, USAGE_TIP_SWITCH) && !groups.contains(&f.collection) {
                groups.push(f.collection);
            }
        }
        let mut fingers = Vec::new();
        for g in groups {
            let get = |p: u16, u: u16| input.iter().find(|f| f.collection == g && f.is(p, u)).map(|f| (*f).clone());
            let (Some(tip), Some(x), Some(y)) = (get(PAGE_DIGITIZER, USAGE_TIP_SWITCH), get(PAGE_DESKTOP, USAGE_X), get(PAGE_DESKTOP, USAGE_Y)) else {
                continue;
            };
            fingers.push(FingerFields { tip, id: get(PAGE_DIGITIZER, USAGE_CONTACT_ID), confidence: get(PAGE_DIGITIZER, USAGE_CONFIDENCE), x, y });
        }
        let first = fingers.first()?;
        let id = first.tip.report_id;
        let x_range = (first.x.logical_max - first.x.logical_min).max(1) as i64;
        let y_range = (first.y.logical_max - first.y.logical_min).max(1) as i64;
        let count = input.iter().find(|f| f.is(PAGE_DIGITIZER, USAGE_CONTACT_COUNT)).map(|f| (*f).clone());
        let button = input.iter().find(|f| f.page == PAGE_BUTTON && f.usage == 1).map(|f| (*f).clone());
        Some(Touchpad {
            id,
            fingers,
            count,
            button,
            x_range,
            y_range,
            contacts: Vec::new(),
            expected: 0,
            track: None,
            scroll_last: None,
            acc_x: 0,
            acc_y: 0,
            acc_scroll: 0,
            touch_start: 0,
            touch_max: 0,
            touch_moved: 0,
            clicked: false,
            button_down: None,
        })
    }

    pub fn report(&mut self, r: &[u8]) {
        if self.id != 0 && r.first() != Some(&self.id) {
            return;
        }
        // Hybrid reporting: the first report of a frame carries the contact
        // count, follow-up reports carry the remaining fingers with count 0.
        let count = self.count.as_ref().and_then(|f| f.extract(r)).unwrap_or(0).max(0) as usize;
        if count > 0 || self.expected == 0 {
            for c in &mut self.contacts {
                c.seen = false;
            }
            self.expected = count;
        }
        let valid = if self.count.is_some() { self.fingers.len().min(self.expected) } else { self.fingers.len() };
        for f in self.fingers.iter().take(valid) {
            let tip = f.tip.extract(r).unwrap_or(0) != 0;
            let confident = f.confidence.as_ref().is_none_or(|c| c.extract(r).unwrap_or(1) != 0);
            let cid = f.id.as_ref().and_then(|c| c.extract(r)).unwrap_or(0);
            let x = f.x.extract(r).unwrap_or(0);
            let y = f.y.extract(r).unwrap_or(0);
            if !(tip && confident) {
                continue;
            }
            match self.contacts.iter_mut().find(|c| c.id == cid) {
                Some(c) => *c = Contact { id: cid, x, y, seen: true },
                None => self.contacts.push(Contact { id: cid, x, y, seen: true }),
            }
        }
        self.expected -= valid.min(self.expected);
        self.contacts.retain(|c| c.seen);
        if self.expected > 0 {
            return; // wait for the rest of the frame
        }
        let button = self.button.as_ref().and_then(|b| b.extract(r)).unwrap_or(0) != 0;
        self.trace_frame(button);
        self.frame(button);
    }

    fn trace_frame(&self, button: bool) {
        let mut line = String::new();
        let _ = write!(line, "palce {}", self.contacts.len());
        for c in &self.contacts {
            let _ = write!(line, "  #{} {},{}", c.id, c.x, c.y);
        }
        if button {
            line.push_str("  [klik]");
        }
        trace::frame(line);
    }

    pub fn describe(&self) -> String {
        let f = &self.fingers[0];
        alloc::format!(
            "touchpad: raport {}, sloty palców {}, X {}..{}, Y {}..{}, licznik kontaktów {}, przycisk {}",
            self.id,
            self.fingers.len(),
            f.x.logical_min,
            f.x.logical_max,
            f.y.logical_min,
            f.y.logical_max,
            if self.count.is_some() { "tak" } else { "nie" },
            if self.button.is_some() { "tak" } else { "nie" }
        )
    }

    fn scale(&self, d: i64) -> i64 {
        // fixed point (x256) pixels, with a little acceleration
        let px = d * PAD_WIDTH_PX * 256 / self.x_range;
        if px.abs() > 12 * 256 { px * 3 / 2 } else { px }
    }

    fn frame(&mut self, button: bool) {
        let now = time::now_ms();
        let n = self.contacts.len();

        // touch session bookkeeping for taps
        if n > 0 && self.touch_max == 0 {
            self.touch_start = now;
            self.touch_moved = 0;
            self.clicked = false;
        }
        self.touch_max = self.touch_max.max(n);

        // physical click of a clickpad
        if button && self.button_down.is_none() {
            let b = if n >= 3 { BTN_MIDDLE } else if n == 2 { BTN_RIGHT } else { BTN_LEFT };
            trace::input(INPUT_BTN, b, 1);
            self.button_down = Some(b);
            self.clicked = true;
        } else if !button {
            if let Some(b) = self.button_down.take() {
                trace::input(INPUT_BTN, b, 0);
            }
        }

        match n {
            1 => {
                let c = self.contacts[0];
                self.scroll_last = None;
                if let Some((id, lx, ly)) = self.track {
                    if id == c.id {
                        let (dx, dy) = ((c.x - lx) as i64, (c.y - ly) as i64);
                        self.touch_moved += dx.abs() + dy.abs();
                        self.acc_x += self.scale(dx);
                        self.acc_y += self.scale(dy);
                        let (ox, oy) = (self.acc_x / 256, self.acc_y / 256);
                        self.acc_x -= ox * 256;
                        self.acc_y -= oy * 256;
                        if ox != 0 {
                            trace::input(INPUT_REL, AXIS_X, ox as i32);
                        }
                        if oy != 0 {
                            trace::input(INPUT_REL, AXIS_Y, oy as i32);
                        }
                    }
                }
                self.track = Some((c.id, c.x, c.y));
            }
            2 => {
                self.track = None;
                let y = (self.contacts[0].y + self.contacts[1].y) / 2;
                if let Some(last) = self.scroll_last {
                    let dy = (y - last) as i64;
                    self.touch_moved += dy.abs();
                    self.acc_scroll += dy;
                    let step = (self.y_range / 30).max(1);
                    let ticks = self.acc_scroll / step;
                    if ticks != 0 {
                        self.acc_scroll -= ticks * step;
                        // content follows the fingers
                        trace::input(INPUT_REL, AXIS_WHEEL, ticks as i32);
                    }
                }
                self.scroll_last = Some(y);
            }
            0 => {
                self.track = None;
                self.scroll_last = None;
                self.acc_scroll = 0;
                if self.touch_max > 0 {
                    let short = now.saturating_sub(self.touch_start) <= TAP_MS;
                    let still = self.touch_moved * 40 < self.x_range;
                    if short && still && !self.clicked {
                        let b = match self.touch_max {
                            1 => BTN_LEFT,
                            2 => BTN_RIGHT,
                            _ => BTN_MIDDLE,
                        };
                        trace::input(INPUT_BTN, b, 1);
                        trace::input(INPUT_BTN, b, 0);
                    }
                    self.touch_max = 0;
                }
            }
            _ => {
                self.track = None;
                self.scroll_last = None;
            }
        }
    }
}
