use std::sync::Arc;

use crate::color::Color32;
use crate::context::{CursorIcon, OpenUrl};
use crate::emath::{Align2, Pos2, Rect, Vec2, pos2, vec2};
use crate::response::{Response, Sense};
use crate::shape::{Icon, Shape, checkmark};
use crate::style::{CornerRadius, Stroke, TextStyle};
use crate::text::{Galley, WidgetText};
use crate::texture::{TextureHandle, TextureId};
use crate::ui::{TextWrapMode, Ui, Widget};

pub mod color_picker;
mod slider;
mod text_edit;

pub use slider::{DragValue, Slider, SliderOrientation};
pub use text_edit::{CCursor, CCursorRange, TextBuffer, TextCursorState, TextEdit, TextEditOutput, TextEditState};

fn galley_pos(ui: &Ui, rect: Rect, size: Vec2) -> Pos2 {
    let l = ui.layout();
    let x = if l.cross_justify || l.main_justify { l.horizontal_align() } else { crate::Align::Min };
    let y = if l.main_justify || (l.is_horizontal() && l.cross_justify) { crate::Align::Center } else { l.vertical_align() };
    Align2([x, y]).align_size_within_rect(size, rect).min.round()
}

fn hand(response: &Response) {
    if response.hovered() && response.enabled {
        response.ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// Static text.
pub struct Label {
    text: WidgetText,
    wrap: Option<TextWrapMode>,
    sense: Option<Sense>,
}

impl Label {
    pub fn new(text: impl Into<WidgetText>) -> Label {
        Label { text: text.into(), wrap: None, sense: None }
    }

    pub fn wrap(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Wrap);
        self
    }

    pub fn truncate(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Truncate);
        self
    }

    pub fn extend(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Extend);
        self
    }

    pub fn wrap_mode(mut self, mode: TextWrapMode) -> Self {
        self.wrap = Some(mode);
        self
    }

    pub fn sense(mut self, sense: Sense) -> Self {
        self.sense = Some(sense);
        self
    }

    pub fn selectable(self, _selectable: bool) -> Self {
        self
    }

    pub fn layout_in_ui(self, ui: &mut Ui) -> (Arc<Galley>, Rect, Response) {
        let mode = self.wrap.unwrap_or_else(|| ui.wrap_mode());
        let width = if ui.layout().is_horizontal() && ui.layout().main_wrap { ui.max_rect().width() } else { ui.available_width() };
        let color = ui.visuals().text_color();
        let galley = match mode {
            TextWrapMode::Wrap => self.text.into_galley(ui.style(), Some(width), TextStyle::Body, color),
            TextWrapMode::Extend => self.text.into_galley(ui.style(), None, TextStyle::Body, color),
            TextWrapMode::Truncate => {
                let g = self.text.into_galley(ui.style(), None, TextStyle::Body, color);
                if g.size().x > width && width > 0.0 {
                    let f = g.format;
                    let short = vise::text::ellipsize(&g.text, f.size(), f.weight(), width as i32);
                    crate::text::layout(short, f, None)
                } else {
                    g
                }
            }
        };
        let (rect, response) = ui.allocate_at_least(galley.size(), self.sense.unwrap_or(Sense::hover()));
        (galley, rect, response)
    }
}

pub(crate) fn paint_galley(ui: &Ui, pos: Pos2, galley: &Arc<Galley>) {
    let f = galley.format;
    if f.background.a() > 0 {
        ui.painter().rect_filled(galley.rect.translate(pos.to_vec2()).expand2(vec2(3.0, 1.0)), 4.0, f.background);
    }
    ui.painter().galley(pos, galley.clone(), f.color);
    if f.underline || f.strikethrough {
        for row in &galley.rows {
            let r = row.rect.translate(pos.to_vec2());
            let y = if f.underline { r.max.y - 2.0 } else { r.center().y };
            ui.painter().hline(r.min.x..=r.max.x, y, Stroke::new(1.0, f.color));
        }
    }
}

impl Widget for Label {
    fn ui(self, ui: &mut Ui) -> Response {
        let (galley, rect, response) = self.layout_in_ui(ui);
        let pos = galley_pos(ui, rect, galley.size());
        paint_galley(ui, pos, &galley);
        response
    }
}

/// A clickable button with text and/or a system icon.
pub struct Button {
    text: WidgetText,
    icon: Option<Icon>,
    image: Option<Image>,
    fill: Option<Color32>,
    stroke: Option<Stroke>,
    small: bool,
    frame: Option<bool>,
    min_size: Vec2,
    selected: bool,
    primary: bool,
    shortcut: WidgetText,
    corner_radius: Option<CornerRadius>,
}

impl Button {
    pub fn new(text: impl Into<WidgetText>) -> Button {
        Button { text: text.into(), icon: None, image: None, fill: None, stroke: None, small: false, frame: None, min_size: Vec2::ZERO, selected: false, primary: false, shortcut: WidgetText::default(), corner_radius: None }
    }

    pub fn icon(icon: Icon) -> Button {
        let mut b = Button::new("");
        b.icon = Some(icon);
        b
    }

    pub fn icon_and_text(icon: Icon, text: impl Into<WidgetText>) -> Button {
        let mut b = Button::new(text);
        b.icon = Some(icon);
        b
    }

    pub fn image(image: impl Into<Image>) -> Button {
        let mut b = Button::new("");
        b.image = Some(image.into());
        b
    }

    pub fn image_and_text(image: impl Into<Image>, text: impl Into<WidgetText>) -> Button {
        let mut b = Button::new(text);
        b.image = Some(image.into());
        b
    }

    pub fn fill(mut self, fill: impl Into<Color32>) -> Self {
        self.fill = Some(fill.into());
        self.frame = Some(true);
        self
    }

    pub fn stroke(mut self, stroke: impl Into<Stroke>) -> Self {
        self.stroke = Some(stroke.into());
        self.frame = Some(true);
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn frame(mut self, frame: bool) -> Self {
        self.frame = Some(frame);
        self
    }

    pub fn min_size(mut self, size: Vec2) -> Self {
        self.min_size = size;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Accent-filled button for the main action of a dialog.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn shortcut_text(mut self, text: impl Into<WidgetText>) -> Self {
        self.shortcut = text.into();
        self
    }

    pub fn corner_radius(mut self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius = Some(r.into());
        self
    }

    pub fn rounding(self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius(r)
    }

    pub fn wrap(self) -> Self {
        self
    }

    pub fn truncate(self) -> Self {
        self
    }
}

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        let in_menu = ui.menu.is_some();
        let s = ui.style().clone();
        let mut padding = if self.small { vec2(4.0, 1.0) } else { s.spacing.button_padding };
        let icon_only = self.text.is_empty() && (self.icon.is_some() || self.image.is_some());
        if icon_only && !self.small {
            padding.x = padding.y.max(6.0);
        }
        let text_color = if self.primary { Color32::from(sys_theme_on_accent(&s.visuals)) } else { s.visuals.text_color() };
        let galley = (!self.text.is_empty()).then(|| self.text.into_galley(&s, None, TextStyle::Button, text_color));
        let shortcut = (!self.shortcut.is_empty()).then(|| self.shortcut.into_galley(&s, None, TextStyle::Body, s.visuals.weak_text_color()));
        let icon_size = match (&self.image, self.icon) {
            (Some(img), _) => img.size_hint(ui),
            (None, Some(_)) => Vec2::splat(s.spacing.icon_width),
            _ => Vec2::ZERO,
        };
        let gap = if galley.is_some() && icon_size.x > 0.0 { s.spacing.icon_spacing } else { 0.0 };
        let text_size = galley.as_ref().map_or(Vec2::ZERO, |g| g.size());
        let shortcut_w = shortcut.as_ref().map_or(0.0, |g| g.size().x + s.spacing.item_spacing.x * 2.0);
        let mut size = vec2(icon_size.x + gap + text_size.x + shortcut_w, icon_size.y.max(text_size.y)) + padding * 2.0;
        if !self.small {
            size.y = size.y.max(s.spacing.interact_size.y);
            if icon_only {
                size.x = size.x.max(size.y);
            }
        }
        size = size.max(self.min_size);
        let (rect, response) = ui.allocate_at_least(size, Sense::click());
        hand(&response);
        if response.clicked() && in_menu {
            ui.ctx().close_menus();
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let v = *s.visuals.widgets.style(&response);
        let frame = self.frame.unwrap_or(!in_menu);
        let radius = self.corner_radius.unwrap_or(v.corner_radius);
        let painter = ui.painter();
        if self.primary {
            let accent = s.visuals.accent;
            let fill = if response.is_pointer_button_down_on() { accent.lerp_to_gamma(Color32::BLACK, 0.15) } else if response.hovered() { accent.lerp_to_gamma(Color32::WHITE, 0.12) } else { accent };
            painter.rect(rect, radius, fill, Stroke::NONE);
        } else if self.selected {
            painter.rect(rect, radius, s.visuals.selection.bg_fill, s.visuals.selection.stroke);
        } else if frame {
            painter.rect(rect, radius, self.fill.unwrap_or(v.weak_bg_fill), self.stroke.unwrap_or(v.bg_stroke));
        } else if response.hovered() || response.is_pointer_button_down_on() {
            painter.rect(rect, radius, v.weak_bg_fill, Stroke::NONE);
        }
        let content_w = icon_size.x + gap + text_size.x;
        let left = in_menu || ui.layout().cross_justify && ui.layout().horizontal_align() == crate::Align::Min;
        let mut x = if left || shortcut.is_some() { rect.min.x + padding.x } else { rect.center().x - content_w * 0.5 };
        let color = if self.primary { text_color } else { v.text_color() };
        if icon_size.x > 0.0 {
            let r = Rect::from_min_size(pos2(x, rect.center().y - icon_size.y * 0.5), icon_size);
            if let Some(img) = &self.image {
                img.paint_at(ui, r);
            } else if let Some(icon) = self.icon {
                painter.icon(icon, r, color);
            }
            x += icon_size.x + gap;
        }
        if let Some(g) = galley {
            let pos = pos2(x, rect.center().y - g.size().y * 0.5).round();
            painter.galley_with_override_text_color(pos, g, color);
        }
        if let Some(g) = shortcut {
            let pos = pos2(rect.max.x - padding.x - g.size().x, rect.center().y - g.size().y * 0.5).round();
            painter.galley(pos, g, s.visuals.weak_text_color());
        }
        response
    }
}

fn sys_theme_on_accent(v: &crate::style::Visuals) -> vise::Color {
    let a = vise::Color::from(v.accent);
    if a.luma() > 170 { vise::Color::BLACK } else { vise::Color::WHITE }
}

pub struct Checkbox<'a> {
    checked: &'a mut bool,
    text: WidgetText,
    indeterminate: bool,
}

impl<'a> Checkbox<'a> {
    pub fn new(checked: &'a mut bool, text: impl Into<WidgetText>) -> Checkbox<'a> {
        Checkbox { checked, text: text.into(), indeterminate: false }
    }

    pub fn without_text(checked: &'a mut bool) -> Checkbox<'a> {
        Checkbox::new(checked, "")
    }

    pub fn indeterminate(mut self, v: bool) -> Self {
        self.indeterminate = v;
        self
    }
}

fn toggle_row(ui: &mut Ui, text: WidgetText) -> (Option<Arc<Galley>>, Rect, Response, f32) {
    let s = ui.style().clone();
    let box_size = s.spacing.icon_width;
    let galley = (!text.is_empty()).then(|| text.into_galley(&s, None, TextStyle::Body, s.visuals.text_color()));
    let text_size = galley.as_ref().map_or(Vec2::ZERO, |g| g.size() + vec2(s.spacing.icon_spacing, 0.0));
    let size = vec2(box_size + text_size.x, box_size.max(text_size.y).max(s.spacing.interact_size.y * 0.8));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    hand(&response);
    (galley, rect, response, box_size)
}

impl Widget for Checkbox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (galley, rect, mut response, size) = toggle_row(ui, self.text);
        if response.clicked() {
            *self.checked = !*self.checked;
            response.mark_changed();
        }
        let v = ui.visuals().clone();
        let w = *v.widgets.style(&response);
        let b = Rect::from_min_size(pos2(rect.min.x, rect.center().y - size * 0.5), Vec2::splat(size));
        let on = *self.checked || self.indeterminate;
        let p = ui.painter();
        if on {
            let fill = if response.hovered() { v.accent.lerp_to_gamma(Color32::WHITE, 0.12) } else { v.accent };
            p.rect_filled(b, 5.0, fill);
            let fg = Color32::from(sys_theme_on_accent(&v));
            if self.indeterminate {
                p.hline(b.min.x + 4.0..=b.max.x - 4.0, b.center().y, Stroke::new(2.0, fg));
            } else {
                p.line(checkmark(b), Stroke::new(2.0, fg));
            }
        } else {
            p.rect(b, 5.0, v.extreme_bg_color, if response.hovered() { v.widgets.hovered.bg_stroke } else { Stroke::new(1.0, w.bg_stroke.color) });
        }
        if let Some(g) = galley {
            let pos = pos2(b.max.x + ui.spacing().icon_spacing, rect.center().y - g.size().y * 0.5).round();
            p.galley_with_override_text_color(pos, g, w.text_color());
        }
        response
    }
}

pub struct RadioButton {
    checked: bool,
    text: WidgetText,
}

impl RadioButton {
    pub fn new(checked: bool, text: impl Into<WidgetText>) -> RadioButton {
        RadioButton { checked, text: text.into() }
    }
}

impl Widget for RadioButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let (galley, rect, response, size) = toggle_row(ui, self.text);
        let v = ui.visuals().clone();
        let w = *v.widgets.style(&response);
        let c = pos2(rect.min.x + size * 0.5, rect.center().y);
        let p = ui.painter();
        if self.checked {
            p.circle_filled(c, size * 0.5, v.accent);
            p.circle_filled(c, size * 0.2, Color32::from(sys_theme_on_accent(&v)));
        } else {
            p.circle(c, size * 0.5, v.extreme_bg_color, if response.hovered() { v.widgets.hovered.bg_stroke } else { Stroke::new(1.0, w.bg_stroke.color) });
        }
        if let Some(g) = galley {
            let pos = pos2(rect.min.x + size + ui.spacing().icon_spacing, rect.center().y - g.size().y * 0.5).round();
            p.galley_with_override_text_color(pos, g, w.text_color());
        }
        response
    }
}

pub struct SelectableLabel {
    selected: bool,
    text: WidgetText,
}

impl SelectableLabel {
    pub fn new(selected: bool, text: impl Into<WidgetText>) -> SelectableLabel {
        SelectableLabel { selected, text: text.into() }
    }
}

impl Widget for SelectableLabel {
    fn ui(self, ui: &mut Ui) -> Response {
        let s = ui.style().clone();
        let padding = vec2(s.spacing.button_padding.x * 0.75, s.spacing.button_padding.y);
        let color = if self.selected { s.visuals.strong_text_color() } else { s.visuals.text_color() };
        let galley = self.text.into_galley(&s, None, TextStyle::Button, color);
        let size = vec2(galley.size().x + padding.x * 2.0, (galley.size().y + padding.y * 2.0).max(s.spacing.interact_size.y));
        let (rect, response) = ui.allocate_at_least(size, Sense::click());
        hand(&response);
        let v = *s.visuals.widgets.style(&response);
        if self.selected {
            ui.painter().rect_filled(rect, v.corner_radius, s.visuals.selection.bg_fill);
        } else if response.hovered() || response.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, v.corner_radius, v.weak_bg_fill);
        }
        let x = if ui.layout().cross_justify || ui.menu.is_some() { rect.min.x + padding.x } else { rect.center().x - galley.size().x * 0.5 };
        let pos = pos2(x, rect.center().y - galley.size().y * 0.5).round();
        ui.painter().galley(pos, galley, color);
        if response.clicked() && ui.menu.is_some() {
            ui.ctx().close_menus();
        }
        response
    }
}

pub struct Link {
    text: WidgetText,
}

impl Link {
    pub fn new(text: impl Into<WidgetText>) -> Link {
        Link { text: text.into() }
    }
}

impl Widget for Link {
    fn ui(self, ui: &mut Ui) -> Response {
        let color = ui.visuals().hyperlink_color;
        let text = self.text.map_rich(|r| r.color(color));
        let (galley, rect, _) = Label::new(text).sense(Sense::click()).layout_in_ui(ui);
        let response = ui.interact(rect, ui.next_auto_id().with("link"), Sense::click());
        hand(&response);
        let pos = galley_pos(ui, rect, galley.size());
        paint_galley(ui, pos, &galley);
        if response.hovered() {
            for row in &galley.rows {
                let r = row.rect.translate(pos.to_vec2());
                ui.painter().hline(r.min.x..=r.max.x, r.max.y - 1.0, Stroke::new(1.0, color));
            }
        }
        response
    }
}

pub struct Hyperlink {
    url: String,
    text: WidgetText,
    new_tab: bool,
}

impl Hyperlink {
    pub fn new(url: impl ToString) -> Hyperlink {
        let url = url.to_string();
        Hyperlink { text: url.clone().into(), url, new_tab: false }
    }

    pub fn from_label_and_url(text: impl Into<WidgetText>, url: impl ToString) -> Hyperlink {
        Hyperlink { url: url.to_string(), text: text.into(), new_tab: false }
    }

    pub fn open_in_new_tab(mut self, v: bool) -> Self {
        self.new_tab = v;
        self
    }
}

impl Widget for Hyperlink {
    fn ui(self, ui: &mut Ui) -> Response {
        let response = Link::new(self.text).ui(ui);
        if response.clicked() || response.middle_clicked() {
            ui.ctx().open_url(OpenUrl { url: self.url.clone(), new_tab: self.new_tab || response.middle_clicked() });
        }
        response.on_hover_text(self.url)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Separator {
    spacing: f32,
    horizontal: Option<bool>,
    grow: f32,
}

impl Default for Separator {
    fn default() -> Separator {
        Separator { spacing: 6.0, horizontal: None, grow: 0.0 }
    }
}

impl Separator {
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn horizontal(mut self) -> Self {
        self.horizontal = Some(true);
        self
    }

    pub fn vertical(mut self) -> Self {
        self.horizontal = Some(false);
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    pub fn shrink(mut self, shrink: f32) -> Self {
        self.grow = -shrink;
        self
    }
}

impl Widget for Separator {
    fn ui(self, ui: &mut Ui) -> Response {
        let horizontal = self.horizontal.unwrap_or(ui.layout().is_vertical());
        let avail = ui.available_size_before_wrap();
        let size = if horizontal {
            vec2(if avail.x.is_finite() { avail.x } else { 0.0 }, self.spacing)
        } else {
            vec2(self.spacing, ui.spacing().interact_size.y)
        };
        let (rect, response) = ui.allocate_at_least(size, Sense::hover());
        let stroke = Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color);
        let c = rect.center().round();
        if horizontal {
            ui.painter().hline(rect.min.x - self.grow..=rect.max.x + self.grow, c.y, stroke);
        } else {
            ui.painter().vline(c.x, rect.min.y - self.grow..=rect.max.y + self.grow, stroke);
        }
        response
    }
}

#[derive(Default)]
pub struct Spinner {
    size: Option<f32>,
    color: Option<Color32>,
}

impl Spinner {
    pub fn new() -> Spinner {
        Spinner::default()
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    pub fn color(mut self, color: impl Into<Color32>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Widget for Spinner {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.size.unwrap_or(ui.spacing().interact_size.y);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let color = self.color.unwrap_or(ui.visuals().accent);
        let t = ui.input(|i| i.time);
        let c = rect.center();
        let r = size * 0.36;
        let head = (t * 10.0) as i32;
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            let age = (head - i).rem_euclid(8) as f32;
            let alpha = 1.0 - age / 9.0;
            ui.painter().circle_filled(c + Vec2::angled(a) * r, size * 0.08, color.gamma_multiply(alpha));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        response
    }
}

pub struct ProgressBar {
    progress: f32,
    width: Option<f32>,
    height: Option<f32>,
    text: Option<WidgetText>,
    percentage: bool,
    animate: bool,
    fill: Option<Color32>,
    corner_radius: Option<CornerRadius>,
}

impl ProgressBar {
    pub fn new(progress: f32) -> ProgressBar {
        ProgressBar { progress: progress.clamp(0.0, 1.0), width: None, height: None, text: None, percentage: false, animate: false, fill: None, corner_radius: None }
    }

    pub fn desired_width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn desired_height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn text(mut self, text: impl Into<WidgetText>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn show_percentage(mut self) -> Self {
        self.percentage = true;
        self
    }

    pub fn animate(mut self, v: bool) -> Self {
        self.animate = v;
        self
    }

    pub fn fill(mut self, c: impl Into<Color32>) -> Self {
        self.fill = Some(c.into());
        self
    }

    pub fn corner_radius(mut self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius = Some(r.into());
        self
    }

    pub fn rounding(self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius(r)
    }
}

impl Widget for ProgressBar {
    fn ui(self, ui: &mut Ui) -> Response {
        let h = self.height.unwrap_or(if self.text.is_some() || self.percentage { 20.0 } else { 8.0 });
        let w = self.width.unwrap_or_else(|| { let a = ui.available_size_before_wrap().x; if a.is_finite() { a } else { 200.0 } });
        let (rect, response) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let v = ui.visuals().clone();
        let radius = self.corner_radius.unwrap_or(CornerRadius::same(h * 0.5));
        let p = ui.painter();
        p.rect_filled(rect, radius, v.extreme_bg_color);
        let fw = (rect.width() * self.progress).max(if self.progress > 0.0 { h } else { 0.0 }).min(rect.width());
        if fw > 0.0 {
            p.rect_filled(Rect::from_min_size(rect.min, vec2(fw, h)), radius, self.fill.unwrap_or(v.accent));
        }
        if self.animate {
            let t = ui.input(|i| i.time) as f32;
            let x = rect.min.x + (t * 0.6 - (t * 0.6).floor()) * rect.width();
            p.with_clip_rect(rect).rect_filled(Rect::from_min_size(pos2(x - h, rect.min.y), vec2(h * 2.0, h)), radius, Color32::from_white_alpha(40));
            ui.ctx().request_repaint();
        }
        let text = self.text.or_else(|| self.percentage.then(|| format!("{}%", (self.progress * 100.0) as i32).into()));
        if let Some(t) = text {
            let g = t.into_galley(ui.style(), None, TextStyle::Small, v.text_color());
            let pos = Align2::CENTER_CENTER.align_size_within_rect(g.size(), rect).min.round();
            ui.painter().galley(pos, g, v.text_color());
        }
        response
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizedTexture {
    pub id: TextureId,
    pub size: Vec2,
}

impl SizedTexture {
    pub fn new(id: TextureId, size: impl Into<Vec2>) -> SizedTexture {
        SizedTexture { id, size: size.into() }
    }

    pub fn from_handle(handle: &TextureHandle) -> SizedTexture {
        SizedTexture { id: handle.id(), size: handle.size_vec2() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImageSource {
    Texture(SizedTexture),
    Icon(Icon),
}

impl From<&TextureHandle> for ImageSource {
    fn from(t: &TextureHandle) -> ImageSource {
        ImageSource::Texture(SizedTexture::from_handle(t))
    }
}

impl From<SizedTexture> for ImageSource {
    fn from(t: SizedTexture) -> ImageSource {
        ImageSource::Texture(t)
    }
}

impl From<(TextureId, Vec2)> for ImageSource {
    fn from((id, size): (TextureId, Vec2)) -> ImageSource {
        ImageSource::Texture(SizedTexture { id, size })
    }
}

impl From<Icon> for ImageSource {
    fn from(i: Icon) -> ImageSource {
        ImageSource::Icon(i)
    }
}

#[derive(Clone, Debug)]
pub struct Image {
    source: ImageSource,
    size: Option<Vec2>,
    max_size: Vec2,
    tint: Color32,
    corner_radius: CornerRadius,
    sense: Sense,
    uv: Rect,
}

impl Image {
    pub fn new(source: impl Into<ImageSource>) -> Image {
        Image { source: source.into(), size: None, max_size: Vec2::INFINITY, tint: Color32::WHITE, corner_radius: CornerRadius::ZERO, sense: Sense::hover(), uv: Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) }
    }

    pub fn from_texture(t: impl Into<SizedTexture>) -> Image {
        Image::new(ImageSource::Texture(t.into()))
    }

    pub fn fit_to_exact_size(mut self, size: Vec2) -> Self {
        self.size = Some(size);
        self
    }

    pub fn max_size(mut self, size: Vec2) -> Self {
        self.max_size = size;
        self
    }

    pub fn max_width(mut self, w: f32) -> Self {
        self.max_size.x = w;
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_size.y = h;
        self
    }

    pub fn shrink_to_fit(self) -> Self {
        self
    }

    pub fn tint(mut self, c: impl Into<Color32>) -> Self {
        self.tint = c.into();
        self
    }

    pub fn corner_radius(mut self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius = r.into();
        self
    }

    pub fn rounding(self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius(r)
    }

    pub fn sense(mut self, s: Sense) -> Self {
        self.sense = s;
        self
    }

    pub fn uv(mut self, uv: Rect) -> Self {
        self.uv = uv;
        self
    }

    fn size_hint(&self, ui: &Ui) -> Vec2 {
        let natural = match &self.source {
            ImageSource::Texture(t) => t.size,
            ImageSource::Icon(_) => Vec2::splat(ui.spacing().icon_width),
        };
        let size = self.size.unwrap_or(natural);
        let k = (self.max_size.x / size.x).min(self.max_size.y / size.y).min(1.0);
        if k.is_finite() && k > 0.0 { size * k } else { size }
    }

    pub fn paint_at(&self, ui: &Ui, rect: Rect) {
        match &self.source {
            ImageSource::Texture(t) => {
                ui.painter().image(t.id, rect, self.uv, self.tint);
            }
            ImageSource::Icon(i) => {
                let color = if self.tint == Color32::WHITE { ui.visuals().text_color() } else { self.tint };
                ui.painter().icon(*i, rect, color);
            }
        }
    }
}

impl<T: Into<ImageSource>> From<T> for Image {
    fn from(s: T) -> Image {
        Image::new(s)
    }
}

impl Widget for Image {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.size_hint(ui);
        let (rect, response) = ui.allocate_exact_size(size, self.sense);
        self.paint_at(ui, rect);
        response
    }
}

pub struct ImageButton {
    image: Image,
    selected: bool,
    frame: bool,
}

impl ImageButton {
    pub fn new(image: impl Into<Image>) -> ImageButton {
        ImageButton { image: image.into(), selected: false, frame: true }
    }

    pub fn selected(mut self, v: bool) -> Self {
        self.selected = v;
        self
    }

    pub fn frame(mut self, v: bool) -> Self {
        self.frame = v;
        self
    }
}

impl Widget for ImageButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut b = Button::image(self.image).selected(self.selected);
        if !self.frame {
            b = b.frame(false);
        }
        b.ui(ui)
    }
}

/// A symbol from the KosixOS icon set.
pub struct IconWidget {
    icon: Icon,
    size: Option<f32>,
    color: Option<Color32>,
}

impl IconWidget {
    pub fn new(icon: Icon) -> IconWidget {
        IconWidget { icon, size: None, color: None }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    pub fn color(mut self, color: impl Into<Color32>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Widget for IconWidget {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.size.unwrap_or(ui.spacing().icon_width);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        ui.painter().add(Shape::Icon { icon: self.icon, rect, color: self.color.unwrap_or(ui.visuals().text_color()) });
        response
    }
}
