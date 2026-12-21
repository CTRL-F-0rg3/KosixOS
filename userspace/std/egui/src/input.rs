use std::collections::BTreeSet;

use crate::emath::{Pos2, Rect, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Escape,
    Tab,
    Backspace,
    Enter,
    Space,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Minus,
    Plus,
    Equals,
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub mac_cmd: bool,
    /// Ctrl on KosixOS.
    pub command: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { alt: false, ctrl: false, shift: false, mac_cmd: false, command: false };
    pub const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };
    pub const CTRL: Modifiers = Modifiers { ctrl: true, ..Modifiers::NONE };
    pub const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
    pub const COMMAND: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };

    pub fn is_none(&self) -> bool {
        !self.alt && !self.ctrl && !self.shift && !self.command
    }

    pub fn any(&self) -> bool {
        !self.is_none()
    }

    pub fn command_only(&self) -> bool {
        self.command && !self.alt && !self.shift
    }

    pub fn shift_only(&self) -> bool {
        self.shift && !self.alt && !self.command && !self.ctrl
    }

    /// Ignores `command` vs `ctrl` differences, like egui does on Linux.
    pub fn matches_logically(&self, pattern: Modifiers) -> bool {
        self.alt == pattern.alt && self.shift == pattern.shift && (self.ctrl || self.command) == (pattern.ctrl || pattern.command)
    }

    pub fn matches_exact(&self, pattern: Modifiers) -> bool {
        self.matches_logically(pattern)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PointerButton {
    Primary = 0,
    Secondary = 1,
    Middle = 2,
    Extra1 = 3,
    Extra2 = 4,
}

pub const NUM_POINTER_BUTTONS: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseWheelUnit {
    #[default]
    Point,
    Line,
    Page,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Copy,
    Cut,
    Paste(String),
    Text(String),
    Key { key: Key, physical_key: Option<Key>, pressed: bool, repeat: bool, modifiers: Modifiers },
    PointerMoved(Pos2),
    PointerButton { pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers },
    /// Second press of a double click (KosixOS reports it from the compositor).
    DoubleClick { pos: Pos2, button: PointerButton },
    PointerGone,
    MouseWheel { unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers },
    WindowFocused(bool),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawInput {
    pub screen_rect: Option<Rect>,
    /// Seconds since some fixed point.
    pub time: Option<f64>,
    pub predicted_dt: f32,
    pub modifiers: Modifiers,
    pub events: Vec<Event>,
    pub focused: bool,
}

const DRAG_THRESHOLD: f32 = 6.0;

#[derive(Clone, Debug, Default)]
pub struct PointerState {
    latest_pos: Option<Pos2>,
    interact_pos: Option<Pos2>,
    delta: Vec2,
    press_origin: Option<Pos2>,
    press_start_time: f64,
    moved_since_press: bool,
    down: [bool; NUM_POINTER_BUTTONS],
    pressed: [bool; NUM_POINTER_BUTTONS],
    released: [bool; NUM_POINTER_BUTTONS],
    double: [bool; NUM_POINTER_BUTTONS],
    pub(crate) press_events: Vec<(PointerButton, Pos2)>,
}

impl PointerState {
    fn begin(&mut self, time: f64, events: &[Event]) {
        let prev = self.latest_pos;
        self.pressed = [false; NUM_POINTER_BUTTONS];
        self.released = [false; NUM_POINTER_BUTTONS];
        self.double = [false; NUM_POINTER_BUTTONS];
        self.press_events.clear();
        for e in events {
            match *e {
                Event::PointerMoved(p) => {
                    self.latest_pos = Some(p);
                    self.interact_pos = Some(p);
                }
                Event::PointerButton { pos, button, pressed, .. } => {
                    self.latest_pos = Some(pos);
                    self.interact_pos = Some(pos);
                    let b = button as usize;
                    if pressed {
                        self.down[b] = true;
                        self.pressed[b] = true;
                        self.press_events.push((button, pos));
                        if button == PointerButton::Primary {
                            self.press_origin = Some(pos);
                            self.press_start_time = time;
                            self.moved_since_press = false;
                        }
                    } else {
                        self.down[b] = false;
                        self.released[b] = true;
                    }
                }
                Event::DoubleClick { button, .. } => self.double[button as usize] = true,
                Event::PointerGone => {
                    self.latest_pos = None;
                    for b in 0..NUM_POINTER_BUTTONS {
                        if self.down[b] {
                            self.down[b] = false;
                            self.released[b] = true;
                        }
                    }
                }
                _ => {}
            }
        }
        self.delta = match (prev, self.latest_pos) {
            (Some(a), Some(b)) => b - a,
            _ => Vec2::ZERO,
        };
        if let (Some(origin), Some(pos)) = (self.press_origin, self.latest_pos)
            && self.down[0] && origin.distance(pos) > DRAG_THRESHOLD {
                self.moved_since_press = true;
            }
    }

    pub(crate) fn end(&mut self) {
        if !self.any_down() {
            self.press_origin = None;
        }
    }

    pub fn hover_pos(&self) -> Option<Pos2> {
        self.latest_pos
    }

    pub fn latest_pos(&self) -> Option<Pos2> {
        self.latest_pos
    }

    pub fn interact_pos(&self) -> Option<Pos2> {
        self.interact_pos
    }

    pub fn has_pointer(&self) -> bool {
        self.latest_pos.is_some()
    }

    pub fn delta(&self) -> Vec2 {
        self.delta
    }

    pub fn is_moving(&self) -> bool {
        self.delta != Vec2::ZERO
    }

    pub fn press_origin(&self) -> Option<Pos2> {
        self.press_origin
    }

    pub fn press_start_time(&self) -> Option<f64> {
        self.press_origin.map(|_| self.press_start_time)
    }

    pub fn is_decidedly_dragging(&self) -> bool {
        self.down[0] && self.moved_since_press
    }

    pub(crate) fn moved_since_press(&self) -> bool {
        self.moved_since_press
    }

    pub fn button_down(&self, b: PointerButton) -> bool {
        self.down[b as usize]
    }

    pub fn button_pressed(&self, b: PointerButton) -> bool {
        self.pressed[b as usize]
    }

    pub fn button_released(&self, b: PointerButton) -> bool {
        self.released[b as usize]
    }

    pub fn button_clicked(&self, b: PointerButton) -> bool {
        self.released[b as usize] && !(b == PointerButton::Primary && self.moved_since_press)
    }

    pub fn button_double_clicked(&self, b: PointerButton) -> bool {
        self.double[b as usize]
    }

    pub fn primary_down(&self) -> bool {
        self.button_down(PointerButton::Primary)
    }

    pub fn primary_pressed(&self) -> bool {
        self.button_pressed(PointerButton::Primary)
    }

    pub fn primary_released(&self) -> bool {
        self.button_released(PointerButton::Primary)
    }

    pub fn primary_clicked(&self) -> bool {
        self.button_clicked(PointerButton::Primary)
    }

    pub fn secondary_down(&self) -> bool {
        self.button_down(PointerButton::Secondary)
    }

    pub fn secondary_pressed(&self) -> bool {
        self.button_pressed(PointerButton::Secondary)
    }

    pub fn secondary_clicked(&self) -> bool {
        self.button_pressed(PointerButton::Secondary)
    }

    pub fn middle_down(&self) -> bool {
        self.button_down(PointerButton::Middle)
    }

    pub fn any_down(&self) -> bool {
        self.down.iter().any(|&d| d)
    }

    pub fn any_pressed(&self) -> bool {
        self.pressed.iter().any(|&d| d)
    }

    pub fn any_released(&self) -> bool {
        self.released.iter().any(|&d| d)
    }

    pub fn any_click(&self) -> bool {
        (0..NUM_POINTER_BUTTONS).any(|b| self.released[b])
    }
}

#[derive(Clone, Debug, Default)]
pub struct InputState {
    pub raw: RawInput,
    pub pointer: PointerState,
    pub screen_rect: Rect,
    pub time: f64,
    pub unstable_dt: f32,
    pub stable_dt: f32,
    pub predicted_dt: f32,
    pub modifiers: Modifiers,
    pub keys_down: BTreeSet<Key>,
    pub events: Vec<Event>,
    pub raw_scroll_delta: Vec2,
    pub smooth_scroll_delta: Vec2,
    pub focused: bool,
}

impl InputState {
    pub(crate) fn begin(&mut self, raw: RawInput) {
        let time = raw.time.unwrap_or(self.time + 1.0 / 60.0);
        let dt = (time - self.time) as f32;
        self.unstable_dt = dt;
        self.stable_dt = dt.clamp(0.0, 0.1);
        self.predicted_dt = if raw.predicted_dt > 0.0 { raw.predicted_dt } else { 1.0 / 60.0 };
        self.time = time;
        if let Some(r) = raw.screen_rect {
            self.screen_rect = r;
        }
        self.modifiers = raw.modifiers;
        self.focused = raw.focused;
        self.pointer.begin(time, &raw.events);
        self.raw_scroll_delta = Vec2::ZERO;
        for e in &raw.events {
            match e {
                Event::Key { key, pressed: true, .. } => {
                    self.keys_down.insert(*key);
                }
                Event::Key { key, pressed: false, .. } => {
                    self.keys_down.remove(key);
                }
                Event::MouseWheel { delta, unit, .. } => {
                    let k = match unit {
                        MouseWheelUnit::Point => 1.0,
                        MouseWheelUnit::Line => 40.0,
                        MouseWheelUnit::Page => self.screen_rect.height().max(1.0),
                    };
                    self.raw_scroll_delta += *delta * k;
                }
                Event::WindowFocused(false) => self.keys_down.clear(),
                _ => {}
            }
        }
        self.smooth_scroll_delta = self.raw_scroll_delta;
        self.events = raw.events.clone();
        self.raw = raw;
    }

    pub fn screen_rect(&self) -> Rect {
        self.screen_rect
    }

    pub fn key_pressed(&self, key: Key) -> bool {
        self.events.iter().any(|e| matches!(e, Event::Key { key: k, pressed: true, .. } if *k == key))
    }

    pub fn key_down(&self, key: Key) -> bool {
        self.keys_down.contains(&key)
    }

    pub fn key_released(&self, key: Key) -> bool {
        self.events.iter().any(|e| matches!(e, Event::Key { key: k, pressed: false, .. } if *k == key))
    }

    pub fn num_presses(&self, key: Key) -> usize {
        self.events.iter().filter(|e| matches!(e, Event::Key { key: k, pressed: true, .. } if *k == key)).count()
    }

    /// Removes a key press from the event list and reports whether it was there.
    pub fn consume_key(&mut self, modifiers: Modifiers, key: Key) -> bool {
        let before = self.events.len();
        self.events.retain(|e| !matches!(e, Event::Key { key: k, pressed: true, modifiers: m, .. } if *k == key && m.matches_logically(modifiers)));
        self.events.len() != before
    }

    pub fn consume_shortcut(&mut self, shortcut: &KeyboardShortcut) -> bool {
        self.consume_key(shortcut.modifiers, shortcut.logical_key)
    }

    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn wants_repaint(&self) -> bool {
        self.pointer.is_moving() || self.pointer.any_down() || !self.events.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyboardShortcut {
    pub modifiers: Modifiers,
    pub logical_key: Key,
}

impl KeyboardShortcut {
    pub const fn new(modifiers: Modifiers, logical_key: Key) -> KeyboardShortcut {
        KeyboardShortcut { modifiers, logical_key }
    }
}
