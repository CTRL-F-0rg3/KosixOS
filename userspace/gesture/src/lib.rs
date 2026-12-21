//! Touchpad gestures shared by every touchpad driver (I2C HID precision
//! touchpads in i2chidd, Synaptics and Elantech on PS/2 in ps2d).
//!
//! A driver hands over each frame of finger positions in pad units
//! (y growing downwards) and gets pointer events back: one finger moves,
//! two fingers scroll (vertically or sideways), taps click (1 = left,
//! 2 = right, 3 = middle), tap then touch again and move drags, three or
//! four fingers swipe, clicking the pad with two fingers is a right click.

#![no_std]

use rt::dev::{AXIS_HWHEEL, GESTURE_SWIPE_DOWN, GESTURE_SWIPE_LEFT, GESTURE_SWIPE_RIGHT, GESTURE_SWIPE_UP, INPUT_BTN, INPUT_GESTURE, INPUT_REL};

const AXIS_X: u16 = 0;
const AXIS_Y: u16 = 1;
const AXIS_WHEEL: u16 = 2;
const BTN_LEFT: u16 = 0;
const BTN_RIGHT: u16 = 1;
const BTN_MIDDLE: u16 = 2;

/// Pointer travel for a swipe across the whole pad, in pixels.
const PAD_WIDTH_PX: i64 = 1100;
const TAP_MS: u64 = 180;
/// A touch this soon after a tap holds the button down (tap-and-drag).
const DRAG_MS: u64 = 250;
/// Wheel step: this fraction of the pad height per tick.
const SCROLL_STEPS: i64 = 30;
/// A swipe fires after the fingers travel this fraction of the pad.
const SWIPE_FRACTION: i64 = 6;

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub id: i32,
    pub x: i32,
    pub y: i32,
}

pub struct Gestures {
    x_range: i64,
    y_range: i64,
    track: Option<Contact>,
    scroll_last: Option<(i32, i32)>,
    scroll_axis: Option<bool>, // true = horizontal
    acc_x: i64,
    acc_y: i64,
    acc_scroll: (i64, i64),
    swipe_start: Option<(i32, i32)>,
    swiped: bool,
    last_tap: u64,
    dragging: bool,
    touch_start: u64,
    touch_max: usize,
    touch_moved: i64,
    clicked: bool,
    button_down: Option<u16>,
}

impl Gestures {
    pub fn new(x_range: i64, y_range: i64) -> Gestures {
        Gestures {
            x_range: x_range.max(1),
            y_range: y_range.max(1),
            track: None,
            scroll_last: None,
            scroll_axis: None,
            acc_x: 0,
            acc_y: 0,
            acc_scroll: (0, 0),
            swipe_start: None,
            swiped: false,
            last_tap: 0,
            dragging: false,
            touch_start: 0,
            touch_max: 0,
            touch_moved: 0,
            clicked: false,
            button_down: None,
        }
    }

    fn scale(&self, d: i64) -> i64 {
        // fixed point (x256) pixels, with a little acceleration
        let px = d * PAD_WIDTH_PX * 256 / self.x_range;
        if px.abs() > 12 * 256 { px * 3 / 2 } else { px }
    }

    /// One frame: every finger on the pad now, the clickpad button and the
    /// time in milliseconds. `emit(kind, code, value)` receives the events.
    pub fn frame(&mut self, contacts: &[Contact], button: bool, now: u64, emit: &mut dyn FnMut(u8, u16, i32)) {
        let n = contacts.len();

        if n > 0 && self.touch_max == 0 {
            self.touch_start = now;
            self.touch_moved = 0;
            self.clicked = false;
            self.swiped = false;
            if n == 1 && now.saturating_sub(self.last_tap) <= DRAG_MS && self.button_down.is_none() {
                emit(INPUT_BTN, BTN_LEFT, 1);
                self.dragging = true;
            }
        }
        self.touch_max = self.touch_max.max(n);

        if button && self.button_down.is_none() && !self.dragging {
            let b = if n >= 3 { BTN_MIDDLE } else if n == 2 { BTN_RIGHT } else { BTN_LEFT };
            emit(INPUT_BTN, b, 1);
            self.button_down = Some(b);
            self.clicked = true;
        } else if !button && let Some(b) = self.button_down.take() {
            emit(INPUT_BTN, b, 0);
        }

        if n != 2 {
            self.scroll_last = None;
            self.scroll_axis = None;
            self.acc_scroll = (0, 0);
        }
        if n < 3 {
            self.swipe_start = None;
        }
        match n {
            1 => self.pointer(contacts[0], emit),
            2 => {
                self.track = None;
                self.two_finger_scroll(contacts, emit);
            }
            0 => {
                self.track = None;
                if self.touch_max > 0 {
                    self.touch_ended(now, emit);
                    self.touch_max = 0;
                }
            }
            _ => {
                self.track = None;
                self.swipe(contacts, emit);
            }
        }
    }

    fn pointer(&mut self, c: Contact, emit: &mut dyn FnMut(u8, u16, i32)) {
        if let Some(last) = self.track
            && last.id == c.id
        {
            let (dx, dy) = ((c.x - last.x) as i64, (c.y - last.y) as i64);
            self.touch_moved += dx.abs() + dy.abs();
            self.acc_x += self.scale(dx);
            self.acc_y += self.scale(dy);
            let (ox, oy) = (self.acc_x / 256, self.acc_y / 256);
            self.acc_x -= ox * 256;
            self.acc_y -= oy * 256;
            if ox != 0 {
                emit(INPUT_REL, AXIS_X, ox as i32);
            }
            if oy != 0 {
                emit(INPUT_REL, AXIS_Y, oy as i32);
            }
        }
        self.track = Some(c);
    }

    /// Scrolls along the axis the fingers first moved on, so a vertical
    /// scroll does not drift sideways. Content follows the fingers.
    fn two_finger_scroll(&mut self, c: &[Contact], emit: &mut dyn FnMut(u8, u16, i32)) {
        let x = (c[0].x + c[1].x) / 2;
        let y = (c[0].y + c[1].y) / 2;
        let step = (self.y_range / SCROLL_STEPS).max(1);
        if let Some((lx, ly)) = self.scroll_last {
            let (dx, dy) = ((x - lx) as i64, (y - ly) as i64);
            self.touch_moved += dx.abs() + dy.abs();
            self.acc_scroll.0 += dx;
            self.acc_scroll.1 += dy;
            if self.scroll_axis.is_none() {
                let (ax, ay) = (self.acc_scroll.0.abs(), self.acc_scroll.1.abs());
                if ax.max(ay) >= step / 2 {
                    self.scroll_axis = Some(ax > ay);
                }
            }
            if let Some(horizontal) = self.scroll_axis {
                // wheel up and pan right are positive, so fingers moving down
                // scroll up while fingers moving right scroll left
                let (acc, axis, sign) = if horizontal { (&mut self.acc_scroll.0, AXIS_HWHEEL, -1) } else { (&mut self.acc_scroll.1, AXIS_WHEEL, 1) };
                let ticks = *acc / step;
                if ticks != 0 {
                    *acc -= ticks * step;
                    emit(INPUT_REL, axis, sign * ticks as i32);
                }
            }
        }
        self.scroll_last = Some((x, y));
    }

    /// Three or more fingers: one swipe per touch, in the direction the
    /// fingers travelled furthest.
    fn swipe(&mut self, c: &[Contact], emit: &mut dyn FnMut(u8, u16, i32)) {
        let n = c.len() as i64;
        let x = c.iter().map(|c| c.x as i64).sum::<i64>() / n;
        let y = c.iter().map(|c| c.y as i64).sum::<i64>() / n;
        let Some((sx, sy)) = self.swipe_start else {
            self.swipe_start = Some((x as i32, y as i32));
            return;
        };
        let (dx, dy) = (x - sx as i64, y - sy as i64);
        self.touch_moved = self.touch_moved.max(dx.abs() + dy.abs());
        if self.swiped {
            return;
        }
        // compare travel as a share of each axis, pads are wider than tall
        let (fx, fy) = (dx * 1000 / self.x_range, dy * 1000 / self.y_range);
        let limit = 1000 / SWIPE_FRACTION;
        let gesture = if fx.abs() >= fy.abs() && fx.abs() >= limit {
            if fx < 0 { GESTURE_SWIPE_LEFT } else { GESTURE_SWIPE_RIGHT }
        } else if fy.abs() > fx.abs() && fy.abs() >= limit {
            if fy < 0 { GESTURE_SWIPE_UP } else { GESTURE_SWIPE_DOWN }
        } else {
            return;
        };
        emit(INPUT_GESTURE, gesture, n as i32);
        self.swiped = true;
    }

    fn touch_ended(&mut self, now: u64, emit: &mut dyn FnMut(u8, u16, i32)) {
        if self.dragging {
            emit(INPUT_BTN, BTN_LEFT, 0);
            self.dragging = false;
            self.last_tap = 0;
            return;
        }
        let short = now.saturating_sub(self.touch_start) <= TAP_MS;
        let still = self.touch_moved * 40 < self.x_range;
        if short && still && !self.clicked && !self.swiped {
            let b = match self.touch_max {
                1 => BTN_LEFT,
                2 => BTN_RIGHT,
                _ => BTN_MIDDLE,
            };
            emit(INPUT_BTN, b, 1);
            emit(INPUT_BTN, b, 0);
            if b == BTN_LEFT {
                self.last_tap = now;
            }
        }
    }
}
