use std::sync::Arc;

use crate::color::Color32;
use crate::context::Context;
use crate::emath::{Align2, Pos2, Rect, Vec2, pos2, vec2};
use crate::id::LayerId;
use crate::style::{CornerRadius, FontId, Shadow, Stroke};
use crate::text::{Galley, TextFormat, layout};
use crate::texture::TextureId;

pub use sys_widgets::icons::Icon;

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Noop,
    Vec(Vec<Shape>),
    Rect { rect: Rect, corner_radius: CornerRadius, fill: Color32, stroke: Stroke },
    Circle { center: Pos2, radius: f32, fill: Color32, stroke: Stroke },
    LineSegment { points: [Pos2; 2], stroke: Stroke },
    Path { points: Vec<Pos2>, closed: bool, fill: Color32, stroke: Stroke },
    Text { pos: Pos2, galley: Arc<Galley>, color: Option<Color32> },
    Shadow { rect: Rect, corner_radius: CornerRadius, shadow: Shadow },
    Image { texture: TextureId, rect: Rect, uv: Rect, tint: Color32 },
    /// A symbol from the KosixOS icon set.
    Icon { icon: Icon, rect: Rect, color: Color32 },
}

impl Shape {
    pub fn rect_filled(rect: Rect, corner_radius: impl Into<CornerRadius>, fill: impl Into<Color32>) -> Shape {
        Shape::Rect { rect, corner_radius: corner_radius.into(), fill: fill.into(), stroke: Stroke::NONE }
    }

    pub fn rect_stroke(rect: Rect, corner_radius: impl Into<CornerRadius>, stroke: impl Into<Stroke>) -> Shape {
        Shape::Rect { rect, corner_radius: corner_radius.into(), fill: Color32::TRANSPARENT, stroke: stroke.into() }
    }

    pub fn circle_filled(center: Pos2, radius: f32, fill: impl Into<Color32>) -> Shape {
        Shape::Circle { center, radius, fill: fill.into(), stroke: Stroke::NONE }
    }

    pub fn circle_stroke(center: Pos2, radius: f32, stroke: impl Into<Stroke>) -> Shape {
        Shape::Circle { center, radius, fill: Color32::TRANSPARENT, stroke: stroke.into() }
    }

    pub fn line_segment(points: [Pos2; 2], stroke: impl Into<Stroke>) -> Shape {
        Shape::LineSegment { points, stroke: stroke.into() }
    }

    pub fn line(points: Vec<Pos2>, stroke: impl Into<Stroke>) -> Shape {
        Shape::Path { points, closed: false, fill: Color32::TRANSPARENT, stroke: stroke.into() }
    }

    pub fn closed_line(points: Vec<Pos2>, stroke: impl Into<Stroke>) -> Shape {
        Shape::Path { points, closed: true, fill: Color32::TRANSPARENT, stroke: stroke.into() }
    }

    pub fn convex_polygon(points: Vec<Pos2>, fill: impl Into<Color32>, stroke: impl Into<Stroke>) -> Shape {
        Shape::Path { points, closed: true, fill: fill.into(), stroke: stroke.into() }
    }

    pub fn galley(pos: Pos2, galley: Arc<Galley>, fallback_color: Color32) -> Shape {
        let _ = fallback_color;
        Shape::Text { pos, galley, color: None }
    }

    pub fn visual_bounding_rect(&self) -> Rect {
        match self {
            Shape::Noop => Rect::NOTHING,
            Shape::Vec(v) => v.iter().fold(Rect::NOTHING, |r, s| r.union(s.visual_bounding_rect())),
            Shape::Rect { rect, stroke, .. } => rect.expand(stroke.width),
            Shape::Circle { center, radius, stroke, .. } => Rect::from_center_size(*center, Vec2::splat(2.0 * (radius + stroke.width))),
            Shape::LineSegment { points, stroke } => Rect::from_two_pos(points[0], points[1]).expand(stroke.width),
            Shape::Path { points, stroke, .. } => points.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_pos(*p))).expand(stroke.width),
            Shape::Text { pos, galley, .. } => galley.rect.translate(pos.to_vec2()),
            Shape::Shadow { rect, shadow, .. } => rect.translate(shadow.offset).expand(shadow.blur + shadow.spread),
            Shape::Image { rect, .. } | Shape::Icon { rect, .. } => *rect,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClippedShape {
    pub clip_rect: Rect,
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeIdx(pub(crate) LayerId, pub(crate) usize);

/// Draws into one layer, limited to a clip rectangle.
#[derive(Clone)]
pub struct Painter {
    ctx: Context,
    layer: LayerId,
    clip_rect: Rect,
    opacity: f32,
}

impl Painter {
    pub fn new(ctx: Context, layer: LayerId, clip_rect: Rect) -> Painter {
        Painter { ctx, layer, clip_rect, opacity: 1.0 }
    }

    pub fn ctx(&self) -> &Context {
        &self.ctx
    }

    pub fn layer_id(&self) -> LayerId {
        self.layer
    }

    pub fn set_layer_id(&mut self, layer: LayerId) {
        self.layer = layer;
    }

    pub fn clip_rect(&self) -> Rect {
        self.clip_rect
    }

    pub fn set_clip_rect(&mut self, rect: Rect) {
        self.clip_rect = rect;
    }

    pub fn with_clip_rect(&self, rect: Rect) -> Painter {
        let mut p = self.clone();
        p.clip_rect = rect.intersect(self.clip_rect);
        p
    }

    pub fn with_layer_id(&self, layer: LayerId) -> Painter {
        let mut p = self.clone();
        p.layer = layer;
        p
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    pub fn is_visible(&self) -> bool {
        self.opacity > 0.0 && self.clip_rect.is_positive()
    }

    fn faded(&self, shape: Shape) -> Shape {
        if self.opacity >= 1.0 {
            return shape;
        }
        let f = |c: Color32| c.gamma_multiply(self.opacity);
        let s = |s: Stroke| Stroke::new(s.width, f(s.color));
        match shape {
            Shape::Rect { rect, corner_radius, fill, stroke } => Shape::Rect { rect, corner_radius, fill: f(fill), stroke: s(stroke) },
            Shape::Circle { center, radius, fill, stroke } => Shape::Circle { center, radius, fill: f(fill), stroke: s(stroke) },
            Shape::LineSegment { points, stroke } => Shape::LineSegment { points, stroke: s(stroke) },
            Shape::Path { points, closed, fill, stroke } => Shape::Path { points, closed, fill: f(fill), stroke: s(stroke) },
            Shape::Text { pos, galley, color } => Shape::Text { pos, color: Some(f(color.unwrap_or(galley.format.color))), galley },
            Shape::Image { texture, rect, uv, tint } => Shape::Image { texture, rect, uv, tint: f(tint) },
            Shape::Icon { icon, rect, color } => Shape::Icon { icon, rect, color: f(color) },
            Shape::Shadow { rect, corner_radius, shadow } => Shape::Shadow { rect, corner_radius, shadow: Shadow { color: f(shadow.color), ..shadow } },
            other => other,
        }
    }

    pub fn add(&self, shape: impl Into<Shape>) -> ShapeIdx {
        let shape = self.faded(shape.into());
        self.ctx.push_shape(self.layer, ClippedShape { clip_rect: self.clip_rect, shape })
    }

    pub fn extend<I: IntoIterator<Item = Shape>>(&self, shapes: I) {
        for s in shapes {
            self.add(s);
        }
    }

    pub fn set(&self, idx: ShapeIdx, shape: impl Into<Shape>) {
        let shape = self.faded(shape.into());
        self.ctx.set_shape(idx, ClippedShape { clip_rect: self.clip_rect, shape });
    }

    pub fn rect(&self, rect: Rect, corner_radius: impl Into<CornerRadius>, fill: impl Into<Color32>, stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::Rect { rect, corner_radius: corner_radius.into(), fill: fill.into(), stroke: stroke.into() })
    }

    pub fn rect_filled(&self, rect: Rect, corner_radius: impl Into<CornerRadius>, fill: impl Into<Color32>) -> ShapeIdx {
        self.add(Shape::rect_filled(rect, corner_radius, fill))
    }

    pub fn rect_stroke(&self, rect: Rect, corner_radius: impl Into<CornerRadius>, stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::rect_stroke(rect, corner_radius, stroke))
    }

    pub fn circle(&self, center: Pos2, radius: f32, fill: impl Into<Color32>, stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::Circle { center, radius, fill: fill.into(), stroke: stroke.into() })
    }

    pub fn circle_filled(&self, center: Pos2, radius: f32, fill: impl Into<Color32>) -> ShapeIdx {
        self.add(Shape::circle_filled(center, radius, fill))
    }

    pub fn circle_stroke(&self, center: Pos2, radius: f32, stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::circle_stroke(center, radius, stroke))
    }

    pub fn line_segment(&self, points: [Pos2; 2], stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::line_segment(points, stroke))
    }

    pub fn line(&self, points: Vec<Pos2>, stroke: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::line(points, stroke))
    }

    pub fn hline(&self, x: impl Into<crate::emath::Rangef>, y: f32, stroke: impl Into<Stroke>) -> ShapeIdx {
        let x = x.into();
        self.line_segment([pos2(x.min, y), pos2(x.max, y)], stroke)
    }

    pub fn vline(&self, x: f32, y: impl Into<crate::emath::Rangef>, stroke: impl Into<Stroke>) -> ShapeIdx {
        let y = y.into();
        self.line_segment([pos2(x, y.min), pos2(x, y.max)], stroke)
    }

    pub fn arrow(&self, origin: Pos2, vec: Vec2, stroke: impl Into<Stroke>) {
        let stroke = stroke.into();
        let tip = origin + vec;
        let dir = vec.normalized();
        let len = vec.length() * 0.25;
        let side = dir.rot90();
        self.line_segment([origin, tip], stroke);
        self.line_segment([tip, tip - dir * len + side * len * 0.6], stroke);
        self.line_segment([tip, tip - dir * len - side * len * 0.6], stroke);
    }

    pub fn shadow(&self, rect: Rect, corner_radius: impl Into<CornerRadius>, shadow: Shadow) -> ShapeIdx {
        self.add(Shape::Shadow { rect, corner_radius: corner_radius.into(), shadow })
    }

    pub fn icon(&self, icon: Icon, rect: Rect, color: impl Into<Color32>) -> ShapeIdx {
        self.add(Shape::Icon { icon, rect, color: color.into() })
    }

    pub fn image(&self, texture: TextureId, rect: Rect, uv: Rect, tint: Color32) -> ShapeIdx {
        self.add(Shape::Image { texture, rect, uv, tint })
    }

    pub fn layout(&self, text: String, font_id: FontId, color: Color32, wrap_width: f32) -> Arc<Galley> {
        layout(text, TextFormat::simple(font_id, color), Some(wrap_width))
    }

    pub fn layout_no_wrap(&self, text: String, font_id: FontId, color: Color32) -> Arc<Galley> {
        layout(text, TextFormat::simple(font_id, color), None)
    }

    pub fn galley(&self, pos: Pos2, galley: Arc<Galley>, fallback_color: Color32) -> ShapeIdx {
        self.add(Shape::galley(pos, galley, fallback_color))
    }

    pub fn galley_with_override_text_color(&self, pos: Pos2, galley: Arc<Galley>, color: Color32) -> ShapeIdx {
        self.add(Shape::Text { pos, galley, color: Some(color) })
    }

    /// Lays out and draws `text` anchored at `pos`; returns where it went.
    pub fn text(&self, pos: Pos2, anchor: Align2, text: impl ToString, font_id: FontId, color: Color32) -> Rect {
        let galley = self.layout_no_wrap(text.to_string(), font_id, color);
        let rect = anchor.anchor_size(pos, galley.size());
        self.galley(rect.min, galley, color);
        rect
    }

    pub fn debug_rect(&self, rect: Rect, color: Color32, text: impl ToString) {
        self.rect_stroke(rect, 0.0, (1.0, color));
        self.text(rect.min, Align2::LEFT_TOP, text, FontId::monospace(11.0), color);
    }
}

impl From<Vec<Shape>> for Shape {
    fn from(v: Vec<Shape>) -> Shape {
        Shape::Vec(v)
    }
}

pub(crate) fn checkmark(rect: Rect) -> Vec<Pos2> {
    let s = rect.width();
    vec![pos2(rect.min.x + s * 0.22, rect.min.y + s * 0.52), pos2(rect.min.x + s * 0.42, rect.min.y + s * 0.72), pos2(rect.min.x + s * 0.78, rect.min.y + s * 0.30)]
}

pub(crate) fn triangle(center: Pos2, size: f32, angle: f32) -> Vec<Pos2> {
    let (s, c) = (angle.sin(), angle.cos());
    let rot = |v: Vec2| center + vec2(v.x * c - v.y * s, v.x * s + v.y * c);
    let h = size * 0.5;
    vec![rot(vec2(-h * 0.6, -h)), rot(vec2(h * 0.7, 0.0)), rot(vec2(-h * 0.6, h))]
}

