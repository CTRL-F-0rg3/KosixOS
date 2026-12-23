use std::ops::RangeInclusive;

use crate::color::Color32;
use crate::context::CursorIcon;
use crate::emath::{Numeric, Rect, pos2, remap_clamp, vec2};
use crate::input::Key;
use crate::response::{Response, Sense};
use crate::style::{Stroke, TextStyle};
use crate::text::WidgetText;
use crate::ui::{Ui, Widget};
use crate::widgets::TextEdit;

type GetSet<'a> = Box<dyn 'a + FnMut(Option<f64>) -> f64>;

fn get_set<'a, N: Numeric>(value: &'a mut N) -> GetSet<'a> {
    Box::new(move |v: Option<f64>| {
        if let Some(v) = v {
            *value = N::from_f64(v);
        }
        value.to_f64()
    })
}

fn format_number(v: f64, integral: bool, min_decimals: usize, max_decimals: usize) -> String {
    if integral {
        return format!("{}", v.round() as i64);
    }
    let mut s = format!("{:.*}", max_decimals, v);
    if s.contains('.') {
        let dot = s.find('.').unwrap_or(s.len());
        while s.len() > dot + 1 + min_decimals && s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let (neg, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.as_str()),
    };
    let mut parts = digits.splitn(2, '.');
    let int = parts.next()?;
    let frac = parts.next().unwrap_or("");
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    let mut v = 0f64;
    for c in int.chars() {
        v = v * 10.0 + c.to_digit(10)? as f64;
    }
    let mut scale = 0.1;
    for c in frac.chars() {
        v += c.to_digit(10)? as f64 * scale;
        scale *= 0.1;
    }
    Some(if neg { -v } else { v })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderOrientation {
    Horizontal,
    Vertical,
}

pub struct Slider<'a> {
    get_set: GetSet<'a>,
    range: RangeInclusive<f64>,
    integral: bool,
    text: WidgetText,
    prefix: String,
    suffix: String,
    step: Option<f64>,
    show_value: bool,
    vertical: bool,
    clamp: bool,
    min_decimals: usize,
    max_decimals: usize,
    trailing_fill: Option<bool>,
    width: Option<f32>,
}

impl<'a> Slider<'a> {
    pub fn new<N: Numeric>(value: &'a mut N, range: RangeInclusive<N>) -> Slider<'a> {
        let range = range.start().to_f64()..=range.end().to_f64();
        Slider {
            get_set: get_set(value),
            range,
            integral: N::INTEGRAL,
            text: WidgetText::default(),
            prefix: String::new(),
            suffix: String::new(),
            step: None,
            show_value: true,
            vertical: false,
            clamp: true,
            min_decimals: 0,
            max_decimals: if N::INTEGRAL { 0 } else { 2 },
            trailing_fill: None,
            width: None,
        }
    }

    pub fn from_get_set(range: RangeInclusive<f64>, get_set: impl 'a + FnMut(Option<f64>) -> f64) -> Slider<'a> {
        Slider {
            get_set: Box::new(get_set),
            range,
            integral: false,
            text: WidgetText::default(),
            prefix: String::new(),
            suffix: String::new(),
            step: None,
            show_value: true,
            vertical: false,
            clamp: true,
            min_decimals: 0,
            max_decimals: 2,
            trailing_fill: None,
            width: None,
        }
    }

    pub fn text(mut self, text: impl Into<WidgetText>) -> Self {
        self.text = text.into();
        self
    }

    pub fn prefix(mut self, p: impl Into<String>) -> Self {
        self.prefix = p.into();
        self
    }

    pub fn suffix(mut self, s: impl Into<String>) -> Self {
        self.suffix = s.into();
        self
    }

    pub fn step_by(mut self, step: f64) -> Self {
        self.step = (step > 0.0).then_some(step);
        self
    }

    pub fn show_value(mut self, v: bool) -> Self {
        self.show_value = v;
        self
    }

    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    pub fn orientation(mut self, o: SliderOrientation) -> Self {
        self.vertical = o == SliderOrientation::Vertical;
        self
    }

    pub fn clamp_to_range(mut self, v: bool) -> Self {
        self.clamp = v;
        self
    }

    pub fn logarithmic(self, _v: bool) -> Self {
        self
    }

    pub fn smart_aim(self, _v: bool) -> Self {
        self
    }

    pub fn integer(mut self) -> Self {
        self.integral = true;
        self.max_decimals = 0;
        self
    }

    pub fn fixed_decimals(mut self, n: usize) -> Self {
        self.min_decimals = n;
        self.max_decimals = n;
        self
    }

    pub fn min_decimals(mut self, n: usize) -> Self {
        self.min_decimals = n;
        self
    }

    pub fn max_decimals(mut self, n: usize) -> Self {
        self.max_decimals = n;
        self
    }

    pub fn trailing_fill(mut self, v: bool) -> Self {
        self.trailing_fill = Some(v);
        self
    }

    /// KosixOS: width of the track itself.
    pub fn desired_width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    fn snap(&self, v: f64) -> f64 {
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let mut v = match self.step {
            Some(s) => lo + ((v - lo) / s).round() * s,
            None => v,
        };
        if self.integral {
            v = v.round();
        }
        if self.clamp { v.clamp(lo.min(hi), hi.max(lo)) } else { v }
    }
}

impl Widget for Slider<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let text = std::mem::take(&mut self.text);
        ui.horizontal(|ui| {
            let s = ui.style().clone();
            let len = self.width.unwrap_or(s.spacing.slider_width);
            let thick = s.spacing.interact_size.y;
            let size = if self.vertical { vec2(thick, len) } else { vec2(len, thick) };
            let (rect, mut response) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let (lo, hi) = (*self.range.start(), *self.range.end());
            let mut value = (self.get_set)(None);
            let handle_r = 8.0f32;
            let track = if self.vertical { rect.shrink2(vec2(0.0, handle_r)) } else { rect.shrink2(vec2(handle_r, 0.0)) };
            if let Some(p) = response.interact_pointer_pos()
                && (response.dragged() || response.clicked() || response.is_pointer_button_down_on()) {
                    let t = if self.vertical { remap_clamp(p.y, track.max.y..=track.min.y, 0.0..=1.0) } else { remap_clamp(p.x, track.min.x..=track.max.x, 0.0..=1.0) };
                    let v = self.snap(lo + (hi - lo) * t as f64);
                    if v != value {
                        value = (self.get_set)(Some(v));
                        response.mark_changed();
                    }
                }
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.has_focus() {
                let step = self.step.unwrap_or(if self.integral { 1.0 } else { (hi - lo) / 100.0 });
                let (inc, dec) = ui.input(|i| (i.num_presses(Key::ArrowRight) + i.num_presses(Key::ArrowUp), i.num_presses(Key::ArrowLeft) + i.num_presses(Key::ArrowDown)));
                let delta = (inc as f64 - dec as f64) * step;
                if delta != 0.0 {
                    let next = self.snap(value + delta);
                    value = (self.get_set)(Some(next));
                    response.mark_changed();
                }
            }
            let t = if hi == lo { 0.0 } else { ((value - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 };
            let v = ui.visuals().clone();
            let p = ui.painter();
            let c = rect.center();
            let rail = if self.vertical { Rect::from_center_size(c, vec2(4.0, track.height())) } else { Rect::from_center_size(c, vec2(track.width(), 4.0)) };
            p.rect_filled(rail, 2.0, v.extreme_bg_color);
            let handle = if self.vertical { pos2(c.x, track.max.y - track.height() * t) } else { pos2(track.min.x + track.width() * t, c.y) };
            if self.trailing_fill.unwrap_or(v.slider_trailing_fill) {
                let filled = if self.vertical { Rect::from_min_max(pos2(rail.min.x, handle.y), rail.max) } else { Rect::from_min_max(rail.min, pos2(handle.x, rail.max.y)) };
                p.rect_filled(filled, 2.0, v.accent);
            }
            let r = if response.hovered() || response.dragged() { handle_r + 1.0 } else { handle_r };
            p.circle_filled(handle + vec2(0.0, 1.0), r + 1.0, Color32::from_black_alpha(40));
            p.circle(handle, r, if v.dark_mode { Color32::from_gray(240) } else { Color32::WHITE }, Stroke::new(2.0, v.accent));
            if self.show_value {
                let label = format!("{}{}{}", self.prefix, format_number(value, self.integral, self.min_decimals, self.max_decimals), self.suffix);
                let g = WidgetText::from(label).into_galley(&s, None, TextStyle::Body, v.text_color());
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, v.text_color());
            }
            if !text.is_empty() {
                ui.label(text);
            }
            response
        })
        .inner
    }
}

pub struct DragValue<'a> {
    get_set: GetSet<'a>,
    speed: f64,
    range: RangeInclusive<f64>,
    integral: bool,
    prefix: String,
    suffix: String,
    min_decimals: usize,
    max_decimals: usize,
}

impl<'a> DragValue<'a> {
    pub fn new<N: Numeric>(value: &'a mut N) -> DragValue<'a> {
        DragValue {
            get_set: get_set(value),
            speed: 1.0,
            range: f64::NEG_INFINITY..=f64::INFINITY,
            integral: N::INTEGRAL,
            prefix: String::new(),
            suffix: String::new(),
            min_decimals: 0,
            max_decimals: if N::INTEGRAL { 0 } else { 3 },
        }
    }

    pub fn speed(mut self, speed: impl Into<f64>) -> Self {
        self.speed = speed.into();
        self
    }

    pub fn range<N: Numeric>(mut self, range: RangeInclusive<N>) -> Self {
        self.range = range.start().to_f64()..=range.end().to_f64();
        self
    }

    pub fn clamp_range<N: Numeric>(self, range: RangeInclusive<N>) -> Self {
        self.range(range)
    }

    pub fn prefix(mut self, p: impl Into<String>) -> Self {
        self.prefix = p.into();
        self
    }

    pub fn suffix(mut self, s: impl Into<String>) -> Self {
        self.suffix = s.into();
        self
    }

    pub fn fixed_decimals(mut self, n: usize) -> Self {
        self.min_decimals = n;
        self.max_decimals = n;
        self
    }

    pub fn min_decimals(mut self, n: usize) -> Self {
        self.min_decimals = n;
        self
    }

    pub fn max_decimals(mut self, n: usize) -> Self {
        self.max_decimals = n;
        self
    }
}

impl Widget for DragValue<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let id = ui.next_auto_id().with("drag_value");
        let editing = ui.memory(|m| m.has_focus(id));
        let value = (self.get_set)(None);
        let clamp = |v: f64, r: &RangeInclusive<f64>| v.clamp(*r.start(), *r.end());
        if editing {
            let mut text = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, || format_number(value, self.integral, 0, self.max_decimals.max(3))).clone());
            let r = TextEdit::singleline(&mut text).id(id).desired_width(ui.spacing().interact_size.x.max(60.0)).ui(ui);
            let mut r = r;
            if r.lost_focus() {
                if let Some(v) = parse_number(&text) {
                    let v = if self.integral { v.round() } else { v };
                    (self.get_set)(Some(clamp(v, &self.range)));
                    r.mark_changed();
                }
                ui.data_mut(|d| d.remove::<String>(id));
            } else {
                ui.data_mut(|d| d.insert_temp(id, text));
            }
            return r;
        }
        let label = format!("{}{}{}", self.prefix, format_number(value, self.integral, self.min_decimals, self.max_decimals), self.suffix);
        let s = ui.style().clone();
        let g = WidgetText::from(label).into_galley(&s, None, TextStyle::Button, s.visuals.text_color());
        let size = vec2((g.size().x + s.spacing.button_padding.x * 2.0).max(s.spacing.interact_size.x), s.spacing.interact_size.y);
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if response.dragged() {
            let dx = response.drag_delta().x as f64;
            if dx != 0.0 {
                let v = value + dx * self.speed;
                let v = if self.integral { v.round() } else { v };
                (self.get_set)(Some(clamp(v, &self.range)));
                response.mark_changed();
            }
        } else if response.clicked() {
            ui.memory_mut(|m| m.request_focus(id));
            ui.ctx().claim_focus();
        }
        let w = *s.visuals.widgets.style(&response);
        ui.painter().rect(rect, w.corner_radius, w.weak_bg_fill, w.bg_stroke);
        let pos = crate::emath::Align2::CENTER_CENTER.align_size_within_rect(g.size(), rect).min.round();
        ui.painter().galley_with_override_text_color(pos, g, w.text_color());
        response
    }
}
