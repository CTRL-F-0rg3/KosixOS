use alloc::string::String;

use sys_theme::Theme;
use vise::text::{self, Align, Weight};
use vise::{Canvas, Color, Paint, Rect};
use wire::Key;

use crate::icons::{Icon, draw_icon};
use crate::input::Input;

pub type Id = u64;

pub fn id(s: &str) -> Id {
    s.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01B3))
}

pub fn child(parent: Id, index: usize) -> Id {
    (parent ^ index as u64).wrapping_mul(0x0100_0000_01B3)
}

const KEY_ENTER: u16 = 0x28;
const KEY_ESCAPE: u16 = 0x29;
const KEY_BACKSPACE: u16 = 0x2A;
const KEY_TAB: u16 = 0x2B;
const KEY_DELETE: u16 = 0x4C;
const KEY_RIGHT: u16 = 0x4F;
const KEY_LEFT: u16 = 0x50;
const KEY_DOWN: u16 = 0x51;
const KEY_UP: u16 = 0x52;
const KEY_HOME: u16 = 0x4A;
const KEY_END: u16 = 0x4D;

#[derive(Clone, Debug, Default)]
pub struct UiState {
    hot: Option<Id>,
    active: Option<Id>,
    focus: Option<Id>,
    caret: usize,
    cursor: u64,
}

impl UiState {
    pub fn focused(&self) -> Option<Id> {
        self.focus
    }

    pub fn set_focus(&mut self, id: Option<Id>) {
        self.focus = id;
        self.caret = usize::MAX;
    }

    pub fn cursor(&self) -> u64 {
        self.cursor
    }

    pub fn active(&self) -> Option<Id> {
        self.active
    }

    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub hovered: bool,
    pub held: bool,
    pub pressed: bool,
    pub clicked: bool,
    pub double: bool,
    pub secondary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEdit {
    None,
    Changed,
    Submitted,
    Cancelled,
}

pub struct Ui<'u, 'c> {
    pub canvas: &'u mut Canvas<'c>,
    pub theme: &'u Theme,
    pub input: &'u Input,
    state: &'u mut UiState,
    hot: Option<Id>,
    cursor: u64,
}

impl<'u, 'c> Ui<'u, 'c> {
    pub fn new(canvas: &'u mut Canvas<'c>, theme: &'u Theme, input: &'u Input, state: &'u mut UiState) -> Self {
        Ui { canvas, theme, input, state, hot: None, cursor: wire::CURSOR_ARROW }
    }

    pub fn finish(self) -> bool {
        let changed = self.state.hot != self.hot;
        self.state.hot = self.hot;
        if self.input.released {
            self.state.active = None;
        }
        if self.input.pressed && self.hot.is_none() {
            self.state.focus = None;
        }
        self.state.cursor = self.cursor;
        changed
    }

    pub fn interact(&mut self, id: Id, rect: Rect) -> Response {
        let i = self.input;
        let over = i.inside && rect.contains(i.x, i.y);
        let free = self.state.active.is_none_or(|a| a == id);
        let hovered = over && free;
        if hovered {
            self.hot = Some(id);
        }
        let mut r = Response { hovered, ..Response::default() };
        if hovered && i.pressed {
            if i.button == 1 {
                r.secondary = true;
            } else {
                self.state.active = Some(id);
                r.pressed = true;
                r.double = i.double;
            }
        }
        if self.state.active == Some(id) {
            r.held = i.down;
            if i.released {
                r.clicked = over;
            }
        }
        r
    }

    pub fn state_focus(&mut self, id: Id) {
        if self.state.focus.is_none() {
            self.state.focus = Some(id);
            self.state.caret = usize::MAX;
        }
    }

    pub fn hand(&mut self) {
        self.cursor = wire::CURSOR_HAND;
    }

    pub fn focus(&mut self, id: Id) {
        self.state.focus = Some(id);
    }

    pub fn clear_focus(&mut self) {
        self.state.focus = None;
    }

    pub fn is_focused(&self, id: Id) -> bool {
        self.state.focus == Some(id)
    }

    pub fn has_focus(&self) -> bool {
        self.state.focus.is_some()
    }

    pub fn set_cursor(&mut self, cursor: u64) {
        self.cursor = cursor;
    }

    fn fill(&mut self, rect: Rect, radius: i32, paint: impl Into<Paint>) {
        self.canvas.fill_rounded(rect, radius, paint);
    }

    pub fn panel(&mut self, rect: Rect) {
        let t = self.theme;
        if t.shadows {
            self.canvas.shadow(rect, t.metrics.radius, 18, t.palette.shadow, 0, 6);
        }
        self.fill(rect, t.metrics.radius, t.palette.surface);
        self.canvas.stroke_rounded(rect, t.metrics.radius, 1, t.palette.border);
    }

    pub fn glass(&mut self, rect: Rect, radius: i32) {
        let t = self.theme;
        if t.shadows {
            self.canvas.shadow(rect, radius, 20, t.palette.shadow, 0, 8);
        }
        self.fill(rect, radius, Paint::Glass(t.palette.glass));
        self.canvas.stroke_rounded(rect, radius, 1, t.palette.border);
    }

    pub fn label(&mut self, rect: Rect, s: &str) {
        let (size, color) = (self.theme.metrics.font, self.theme.palette.text);
        self.text(rect, s, size, Weight::Regular, color, Align::Left);
    }

    pub fn dim(&mut self, rect: Rect, s: &str) {
        let (size, color) = (self.theme.metrics.font_small, self.theme.palette.text_dim);
        self.text(rect, s, size, Weight::Regular, color, Align::Left);
    }

    pub fn heading(&mut self, rect: Rect, s: &str) {
        let (size, color) = (self.theme.metrics.font_title, self.theme.palette.text);
        self.text(rect, s, size, Weight::Bold, color, Align::Left);
    }

    pub fn text(&mut self, rect: Rect, s: &str, size: u16, weight: Weight, color: Color, align: Align) {
        let fitted = text::ellipsize(s, size, weight, rect.w);
        self.canvas.text_aligned(rect, &fitted, size, weight, color, align);
    }

    pub fn separator(&mut self, rect: Rect) {
        let y = rect.y + rect.h / 2;
        self.canvas.fill_rect(Rect::new(rect.x, y, rect.w, 1), self.theme.palette.border);
    }

    fn button_face(&mut self, rect: Rect, r: Response, primary: bool) {
        let p = &self.theme.palette;
        let radius = self.theme.metrics.radius_small;
        let base = if primary { p.accent } else { p.surface_alt };
        let face = if r.held {
            base.darken(40)
        } else if r.hovered {
            base.lighten(22)
        } else {
            base
        };
        let border = p.border;
        self.fill(rect, radius, face);
        if !primary {
            self.canvas.stroke_rounded(rect, radius, 1, border);
        }
    }

    pub fn button(&mut self, rect: Rect, label: &str) -> bool {
        self.button_with(id(label), rect, label, false).clicked
    }

    pub fn primary(&mut self, rect: Rect, label: &str) -> bool {
        self.button_with(id(label), rect, label, true).clicked
    }

    pub fn button_with(&mut self, id: Id, rect: Rect, label: &str, primary: bool) -> Response {
        let r = self.interact(id, rect);
        if r.hovered {
            self.hand();
        }
        self.button_face(rect, r, primary);
        let p = &self.theme.palette;
        let color = if primary { p.on_accent } else { p.text };
        let size = self.theme.metrics.font;
        self.text(rect.inset(6), label, size, Weight::Medium, color, Align::Center);
        r
    }

    pub fn icon_button(&mut self, id: Id, rect: Rect, icon: Icon) -> Response {
        let r = self.interact(id, rect);
        let p = &self.theme.palette;
        let (hover, pressed, color) = (p.hover, p.pressed, p.text);
        if r.held {
            self.fill(rect, self.theme.metrics.radius_small, pressed);
        } else if r.hovered {
            self.fill(rect, self.theme.metrics.radius_small, hover);
        }
        if r.hovered {
            self.hand();
        }
        let s = rect.w.min(rect.h) * 3 / 5;
        draw_icon(self.canvas, icon, rect.centered(s, s), color);
        r
    }

    pub fn toggle(&mut self, id: Id, rect: Rect, value: &mut bool) -> bool {
        let r = self.interact(id, rect);
        if r.hovered {
            self.hand();
        }
        if r.clicked {
            *value = !*value;
        }
        let p = &self.theme.palette;
        let track = Rect::new(rect.right() - 40, rect.y + (rect.h - 22) / 2, 40, 22);
        let color = if *value { p.accent } else { p.pressed };
        let knob_x = if *value { track.right() - 11 } else { track.x + 11 };
        let knob = if r.hovered { Color::WHITE } else { Color::WHITE.darken(12) };
        self.fill(track, 11, color);
        self.canvas.fill_circle(knob_x, track.y + 11, 8, knob);
        r.clicked
    }

    pub fn switch(&mut self, rect: Rect, label: &str, value: &mut bool) -> bool {
        self.label(Rect::new(rect.x, rect.y, rect.w - 48, rect.h), label);
        self.toggle(id(label), rect, value)
    }

    pub fn checkbox(&mut self, rect: Rect, label: &str, value: &mut bool) -> bool {
        let r = self.interact(id(label), rect);
        if r.hovered {
            self.hand();
        }
        if r.clicked {
            *value = !*value;
        }
        let p = &self.theme.palette;
        let (accent, on_accent, border) = (p.accent, p.on_accent, p.border);
        let bx = Rect::new(rect.x, rect.y + (rect.h - 18) / 2, 18, 18);
        if *value {
            self.fill(bx, 5, accent);
            draw_icon(self.canvas, Icon::Check, bx.inset(2), on_accent);
        } else {
            self.canvas.stroke_rounded(bx, 5, 2, if r.hovered { accent } else { border });
        }
        self.label(Rect::new(bx.right() + 8, rect.y, rect.w - 26, rect.h), label);
        r.clicked
    }

    pub fn slider(&mut self, id: Id, rect: Rect, value: &mut i32, min: i32, max: i32) -> bool {
        let r = self.interact(id, rect);
        let span = (max - min).max(1);
        let before = *value;
        if r.held || r.pressed {
            let t = (self.input.x - rect.x).clamp(0, rect.w);
            *value = min + t * span / rect.w.max(1);
        }
        if r.hovered && self.input.scroll != 0 {
            *value = (*value - self.input.scroll.signum() * (span / 20).max(1)).clamp(min, max);
        }
        if r.hovered {
            self.hand();
        }
        let p = &self.theme.palette;
        let (accent, track) = (p.accent, p.pressed);
        let cy = rect.y + rect.h / 2;
        let x = rect.x + (*value - min) * rect.w / span;
        self.fill(Rect::new(rect.x, cy - 3, rect.w, 6), 3, track);
        self.fill(Rect::new(rect.x, cy - 3, x - rect.x, 6), 3, accent);
        self.canvas.fill_circle(x, cy, if r.hovered || r.held { 9 } else { 8 }, Color::WHITE);
        *value != before
    }

    pub fn progress(&mut self, rect: Rect, value: i32, max: i32) {
        let p = &self.theme.palette;
        let (accent, track) = (p.accent, p.pressed);
        let radius = rect.h / 2;
        self.fill(rect, radius, track);
        let w = rect.w * value.clamp(0, max.max(1)) / max.max(1);
        if w > 0 {
            self.fill(Rect::new(rect.x, rect.y, w.max(rect.h), rect.h), radius, accent);
        }
    }

    pub fn text_field(&mut self, id: Id, rect: Rect, value: &mut String, placeholder: &str) -> TextEdit {
        self.field(id, rect, value, placeholder, false)
    }

    /// A text field that shows a dot for every character, for passwords.
    pub fn secret_field(&mut self, id: Id, rect: Rect, value: &mut String, placeholder: &str) -> TextEdit {
        self.field(id, rect, value, placeholder, true)
    }

    fn field(&mut self, id: Id, rect: Rect, value: &mut String, placeholder: &str, secret: bool) -> TextEdit {
        let r = self.interact(id, rect);
        if r.pressed {
            self.state.focus = Some(id);
            self.state.caret = usize::MAX;
        }
        if r.hovered {
            self.cursor = wire::CURSOR_TEXT;
        }
        let focused = self.state.focus == Some(id);
        let mut result = TextEdit::None;
        if focused {
            self.state.caret = self.state.caret.min(value.len());
            while !value.is_char_boundary(self.state.caret) {
                self.state.caret -= 1;
            }
            for key in self.input.keys.iter().copied() {
                let edit = edit_text(value, &mut self.state.caret, key);
                if edit != TextEdit::None {
                    result = edit;
                }
            }
            if result == TextEdit::Cancelled {
                self.state.focus = None;
            }
        }
        let t = self.theme;
        let p = &t.palette;
        let radius = t.metrics.radius_small;
        self.fill(rect, radius, p.surface_alt);
        self.canvas.stroke_rounded(rect, radius, if focused { 2 } else { 1 }, if focused { p.accent } else { p.border });
        let inner = rect.inset(10);
        let size = t.metrics.font;
        let (text_color, dim, accent) = (p.text, p.text_dim, p.accent);
        if value.is_empty() && !focused {
            self.text(inner, placeholder, size, Weight::Regular, dim, Align::Left);
        } else {
            let before = &value[..self.state.caret.min(value.len())];
            let (shown, before) = if secret {
                ("\u{2022}".repeat(value.chars().count()), "\u{2022}".repeat(before.chars().count()))
            } else {
                (value.clone(), String::from(before))
            };
            let caret_px = text::measure(&before, size, Weight::Regular);
            let shift = (caret_px - inner.w + 2).max(0);
            let h = text::metrics(size, Weight::Regular).height;
            let y = rect.y + (rect.h - h) / 2;
            self.canvas.clipped(inner, |c| {
                c.text(inner.x - shift, y, &shown, size, Weight::Regular, text_color);
                if focused {
                    c.fill_rect(Rect::new(inner.x - shift + caret_px, y, 2, h), accent);
                }
            });
        }
        result
    }

    pub fn list(&mut self, id: Id, rect: Rect, items: &[&str], selected: &mut usize, scroll: &mut i32) -> Option<usize> {
        let t = self.theme;
        let row_h = t.metrics.control_height;
        let total = items.len() as i32 * row_h;
        let max_scroll = (total - rect.h).max(0);
        let over = self.input.inside && rect.contains(self.input.x, self.input.y);
        if over && self.input.scroll != 0 {
            *scroll = (*scroll + self.input.scroll * row_h).clamp(0, max_scroll);
        }
        let mut activated = None;
        if self.state.focus == Some(id) {
            for key in self.input.keys.iter() {
                match key.usage {
                    KEY_DOWN => *selected = (*selected + 1).min(items.len().saturating_sub(1)),
                    KEY_UP => *selected = selected.saturating_sub(1),
                    KEY_ENTER => activated = Some(*selected),
                    _ => {}
                }
            }
            let sel_top = *selected as i32 * row_h;
            *scroll = (*scroll).clamp((sel_top + row_h - rect.h).max(0), sel_top.min(max_scroll));
        }
        let (radius, size) = (t.metrics.radius_small, t.metrics.font);
        let p = t.palette;
        let canvas_clip = rect;
        let first = (*scroll / row_h) as usize;
        let mut clicked = None;
        for (i, item) in items.iter().enumerate().skip(first) {
            let row = Rect::new(rect.x, rect.y + i as i32 * row_h - *scroll, rect.w, row_h);
            if row.y >= rect.bottom() {
                break;
            }
            let r = self.interact(child(id, i), row.intersect(&canvas_clip));
            if r.pressed {
                *selected = i;
                self.state.focus = Some(id);
                if r.double {
                    clicked = Some(i);
                }
            }
            let canvas = &mut *self.canvas;
            canvas.clipped(canvas_clip, |c| {
                if i == *selected {
                    c.fill_rounded(row.inset(2), radius, p.accent.fade(0x50));
                } else if r.hovered {
                    c.fill_rounded(row.inset(2), radius, p.hover);
                }
                let label = text::ellipsize(item, size, Weight::Regular, row.w - 24);
                c.text_aligned(Rect::new(row.x + 12, row.y, row.w - 24, row.h), &label, size, Weight::Regular, p.text, Align::Left);
            });
        }
        activated.or(clicked)
    }

    pub fn bubble_size(&self, s: &str) -> (i32, i32) {
        let size = self.theme.metrics.font_small;
        (text::measure(s, size, Weight::Medium) + 20, text::metrics(size, Weight::Medium).height + 12)
    }

    pub fn bubble(&mut self, x: i32, y: i32, s: &str) {
        let (w, h) = self.bubble_size(s);
        let r = Rect::new(x, y, w, h);
        self.glass(r, h / 2);
        let (size, color) = (self.theme.metrics.font_small, self.theme.palette.text);
        self.canvas.text_aligned(r, s, size, Weight::Medium, color, Align::Center);
    }

    pub fn tooltip(&mut self, anchor: Rect, s: &str, above: bool) {
        let (w, h) = self.bubble_size(s);
        let bounds = self.canvas.bounds();
        let x = (anchor.x + (anchor.w - w) / 2).clamp(bounds.x + 4, (bounds.right() - w - 4).max(bounds.x + 4));
        let y = if above { anchor.y - h - 8 } else { anchor.bottom() + 8 };
        self.bubble(x, y, s);
    }

    pub fn badge(&mut self, cx: i32, cy: i32, count: u32) {
        let p = &self.theme.palette;
        let (bg, fg) = (p.danger, Color::WHITE);
        let s = alloc::format!("{}", count.min(99));
        let w = (text::measure(&s, 11, Weight::Bold) + 10).max(18);
        let r = Rect::new(cx - w / 2, cy - 9, w, 18);
        self.fill(r, 9, bg);
        self.canvas.text_aligned(r, &s, 11, Weight::Bold, fg, Align::Center);
    }
}

pub fn edit_text(value: &mut String, caret: &mut usize, key: Key) -> TextEdit {
    let prev = |v: &str, c: usize| v[..c].char_indices().next_back().map_or(0, |(i, _)| i);
    let next = |v: &str, c: usize| v[c..].chars().next().map_or(c, |ch| c + ch.len_utf8());
    match key.usage {
        KEY_ENTER => return TextEdit::Submitted,
        KEY_ESCAPE => return TextEdit::Cancelled,
        KEY_TAB => return TextEdit::None,
        KEY_BACKSPACE => {
            if *caret > 0 {
                let p = prev(value, *caret);
                value.replace_range(p..*caret, "");
                *caret = p;
                return TextEdit::Changed;
            }
            return TextEdit::None;
        }
        KEY_DELETE => {
            if *caret < value.len() {
                let n = next(value, *caret);
                value.replace_range(*caret..n, "");
                return TextEdit::Changed;
            }
            return TextEdit::None;
        }
        KEY_LEFT => *caret = prev(value, *caret),
        KEY_RIGHT => *caret = next(value, *caret),
        KEY_HOME => *caret = 0,
        KEY_END => *caret = value.len(),
        _ => {
            if let Some(ch) = key.text.filter(|c| !c.is_control()) {
                value.insert(*caret, ch);
                *caret += ch.len_utf8();
                return TextEdit::Changed;
            }
        }
    }
    TextEdit::None
}
