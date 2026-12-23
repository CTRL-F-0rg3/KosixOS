use crate::color::Color32;
use crate::emath::Rect;
use crate::response::{InnerResponse, Sense};
use crate::shape::Shape;
use crate::style::{CornerRadius, Margin, Shadow, Stroke, Style};
use crate::ui::Ui;

/// Background, border, shadow and padding around some content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub inner_margin: Margin,
    pub outer_margin: Margin,
    pub corner_radius: CornerRadius,
    pub shadow: Shadow,
    pub fill: Color32,
    pub stroke: Stroke,
}

impl Frame {
    pub const NONE: Frame = Frame { inner_margin: Margin::ZERO, outer_margin: Margin::ZERO, corner_radius: CornerRadius::ZERO, shadow: Shadow::NONE, fill: Color32::TRANSPARENT, stroke: Stroke::NONE };

    pub fn new() -> Frame {
        Frame::NONE
    }

    pub fn none() -> Frame {
        Frame::NONE
    }

    pub fn group(style: &Style) -> Frame {
        Frame { inner_margin: Margin::same(8.0), corner_radius: style.visuals.widgets.noninteractive.corner_radius, stroke: style.visuals.widgets.noninteractive.bg_stroke, ..Frame::NONE }
    }

    pub fn side_top_panel(style: &Style) -> Frame {
        Frame { inner_margin: Margin::symmetric(8.0, 4.0), fill: style.visuals.panel_fill, ..Frame::NONE }
    }

    pub fn central_panel(style: &Style) -> Frame {
        Frame { inner_margin: Margin::same(style.spacing.window_margin.left), fill: style.visuals.panel_fill, ..Frame::NONE }
    }

    pub fn window(style: &Style) -> Frame {
        let v = &style.visuals;
        Frame { inner_margin: style.spacing.window_margin, corner_radius: v.window_corner_radius, shadow: v.window_shadow, fill: v.window_fill, stroke: v.window_stroke, ..Frame::NONE }
    }

    pub fn popup(style: &Style) -> Frame {
        let v = &style.visuals;
        Frame { inner_margin: style.spacing.menu_margin, corner_radius: v.menu_corner_radius, shadow: v.popup_shadow, fill: v.window_fill, stroke: v.window_stroke, ..Frame::NONE }
    }

    pub fn menu(style: &Style) -> Frame {
        Frame::popup(style)
    }

    pub fn canvas(style: &Style) -> Frame {
        Frame { inner_margin: Margin::same(2.0), corner_radius: style.visuals.widgets.noninteractive.corner_radius, fill: style.visuals.extreme_bg_color, stroke: style.visuals.window_stroke, ..Frame::NONE }
    }

    pub fn dark_canvas(style: &Style) -> Frame {
        Frame { fill: Color32::from_black_alpha(250), ..Frame::canvas(style) }
    }

    pub fn inner_margin(mut self, m: impl Into<Margin>) -> Self {
        self.inner_margin = m.into();
        self
    }

    pub fn outer_margin(mut self, m: impl Into<Margin>) -> Self {
        self.outer_margin = m.into();
        self
    }

    pub fn corner_radius(mut self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius = r.into();
        self
    }

    pub fn rounding(self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius(r)
    }

    pub fn shadow(mut self, s: Shadow) -> Self {
        self.shadow = s;
        self
    }

    pub fn fill(mut self, c: impl Into<Color32>) -> Self {
        self.fill = c.into();
        self
    }

    pub fn stroke(mut self, s: impl Into<Stroke>) -> Self {
        self.stroke = s.into();
        self
    }

    pub fn multiply_with_opacity(mut self, opacity: f32) -> Self {
        self.fill = self.fill.gamma_multiply(opacity);
        self.stroke.color = self.stroke.color.gamma_multiply(opacity);
        self.shadow.color = self.shadow.color.gamma_multiply(opacity);
        self
    }

    pub fn paint(&self, rect: Rect) -> Shape {
        let mut v = std::vec::Vec::new();
        if self.shadow.color.a() > 0 && self.shadow.blur > 0.0 {
            v.push(Shape::Shadow { rect: rect.expand(self.shadow.spread), corner_radius: self.corner_radius, shadow: self.shadow });
        }
        v.push(Shape::Rect { rect, corner_radius: self.corner_radius, fill: self.fill, stroke: self.stroke });
        Shape::Vec(v)
    }

    pub fn total_margin(&self) -> Margin {
        let (a, b) = (self.inner_margin, self.outer_margin);
        Margin { left: a.left + b.left, right: a.right + b.right, top: a.top + b.top, bottom: a.bottom + b.bottom }
    }

    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let avail = ui.available_rect_before_wrap();
        let m = self.total_margin();
        let content_max = Rect::from_min_max(avail.min + m.left_top(), avail.max - m.right_bottom());
        let bg = ui.painter().add(Shape::Noop);
        let layout = *ui.layout();
        let mut child = ui.new_child(content_max, layout);
        let inner = add_contents(&mut child);
        let content = child.min_rect();
        let frame_rect = Rect::from_min_max(content.min - self.inner_margin.left_top(), content.max + self.inner_margin.right_bottom());
        ui.painter().set(bg, self.paint(frame_rect));
        let outer = Rect::from_min_max(frame_rect.min - self.outer_margin.left_top(), frame_rect.max + self.outer_margin.right_bottom());
        ui.advance_cursor_after_rect(outer);
        let response = ui.interact(frame_rect, child.id(), Sense::hover());
        InnerResponse::new(inner, response)
    }
}
