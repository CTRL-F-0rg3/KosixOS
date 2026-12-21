//! Turns HID reports into pointer events.
//!
//! Precision touchpads (Windows PTP: digitizer "Touch Pad" collection with
//! per-finger contacts) are driven in multi-touch mode, the gestures come
//! from the shared `gesture` crate. Anything else that has a mouse
//! collection is read as a mouse.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use gesture::Gestures;
use rt::dev::{INPUT_BTN, INPUT_REL};
use rt::time;

use crate::hid::*;
use crate::trace;

const AXIS_X: u16 = 0;
const AXIS_Y: u16 = 1;
const AXIS_WHEEL: u16 = 2;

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

    pub fn report_id(&self) -> u8 {
        self.id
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
    contacts: Vec<Contact>,
    expected: usize,
    gestures: Gestures,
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
            contacts: Vec::new(),
            expected: 0,
            gestures: Gestures::new(x_range, y_range),
        })
    }

    pub fn report_id(&self) -> u8 {
        self.id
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

    fn frame(&mut self, button: bool) {
        let fingers: Vec<gesture::Contact> = self.contacts.iter().map(|c| gesture::Contact { id: c.id, x: c.x, y: c.y }).collect();
        self.gestures.frame(&fingers, button, time::now_ms(), &mut trace::input);
    }
}
