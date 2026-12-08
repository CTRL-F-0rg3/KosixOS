use alloc::string::String;

use vise::{Canvas, Color, Rect, Weight, vise};

use crate::input::{Key, KeyEvent};
use crate::theme::Theme;

pub fn slider(c: &mut Canvas, r: Rect, value: i32, max: i32, theme: &Theme) {
    let track = Rect::new(r.x, r.y + r.h / 2 - 3, r.w, 6);
    let fill_w = (r.w * value / max.max(1)).clamp(0, r.w);
    let knob_x = r.x + fill_w;
    let cy = r.y + r.h / 2;
    let p = theme.palette;
    vise! { c =>
        rect(track) { radius: 3; fill: p.surface_hover; }
        rect(Rect::new(track.x, track.y, fill_w, track.h)) { radius: 3; hgradient: theme.accent.lighten(40), theme.accent; }
        shadow(Rect::new(knob_x - 8, cy - 8, 16, 16)) { radius: 8; blur: 4; color: p.shadow.with_alpha(140); offset: 0, 1; }
        circle(knob_x, cy, 8) { fill: Color::WHITE; border: 1, p.border; }
    }
}

pub fn slider_value(r: Rect, x: i32, max: i32) -> i32 {
    ((x - r.x) * max / r.w.max(1)).clamp(0, max)
}

pub fn toggle(c: &mut Canvas, r: Rect, on: bool, theme: &Theme) {
    let p = theme.palette;
    let knob_x = if on { r.right() - r.h / 2 } else { r.x + r.h / 2 };
    vise! { c =>
        rect(r) { radius: r.h / 2; fill: if on { theme.accent } else { p.surface_hover }; border: 1, p.border; }
        circle(knob_x, r.y + r.h / 2, r.h / 2 - 3) { fill: Color::WHITE; }
    }
}

pub fn card(c: &mut Canvas, r: Rect, theme: &Theme) {
    vise! { c =>
        rect(r) { radius: 12; fill: theme.palette.surface; border: 1, theme.palette.border.fade(160); }
    }
}

pub fn scrollbar(c: &mut Canvas, area: Rect, offset: i32, content: i32, theme: &Theme) {
    if content <= area.h {
        return;
    }
    let h = (area.h * area.h / content).max(24);
    let y = area.y + (area.h - h) * offset / (content - area.h).max(1);
    vise! { c =>
        rect(Rect::new(area.right() - 6, y, 4, h)) { radius: 2; fill: theme.palette.text_faint.with_alpha(110); }
    }
}

#[derive(Default, Clone)]
pub struct TextField {
    pub text: String,
    pub cursor: usize,
}

impl TextField {
    pub fn set(&mut self, s: &str) {
        self.text = String::from(s);
        self.cursor = self.text.len();
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub fn key(&mut self, ev: &KeyEvent) -> bool {
        if !ev.pressed {
            return false;
        }
        if let Some(ch) = ev.text
            && !ch.is_control() {
                self.text.insert(self.cursor, ch);
                self.cursor += ch.len_utf8();
                return true;
            }
        match ev.key {
            Key::Backspace if self.cursor > 0 => {
                let prev = self.text[..self.cursor].chars().next_back().map(|c| c.len_utf8()).unwrap_or(1);
                self.cursor -= prev;
                self.text.remove(self.cursor);
                true
            }
            Key::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
                true
            }
            Key::Left if self.cursor > 0 => {
                self.cursor -= self.text[..self.cursor].chars().next_back().map(|c| c.len_utf8()).unwrap_or(1);
                true
            }
            Key::Right if self.cursor < self.text.len() => {
                self.cursor += self.text[self.cursor..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                true
            }
            Key::Home => {
                self.cursor = 0;
                true
            }
            Key::End => {
                self.cursor = self.text.len();
                true
            }
            _ => false,
        }
    }

    pub fn draw(&self, c: &mut Canvas, x: i32, y: i32, size: u16, color: Color, caret: Option<Color>) -> i32 {
        let w = c.text(x, y, &self.text, size, Weight::Regular, color);
        if let Some(cc) = caret {
            let cx = x + vise::text::measure(&self.text[..self.cursor], size, Weight::Regular);
            let h = vise::text::metrics(size, Weight::Regular).height;
            vise! { c =>
                rect(Rect::new(cx, y + 1, 2, h - 2)) { radius: 1; fill: cc; }
            }
        }
        w
    }
}
