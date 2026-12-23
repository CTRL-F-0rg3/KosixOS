use crate::canvas::{Canvas, Paint};
use crate::color::Color;
use crate::geom::{Radii, Rect};
use crate::image::{Image, Mask};
use crate::text::{self, Align, Weight};

pub trait Node {
    fn draw(self, c: &mut Canvas);
}

pub trait Scope {
    fn scope(self, c: &mut Canvas, f: impl FnOnce(&mut Canvas));
}

pub mod kw {
    #![allow(non_upper_case_globals)]
    use crate::text::{Align, Weight};

    pub const regular: Weight = Weight::Regular;
    pub const medium: Weight = Weight::Medium;
    pub const bold: Weight = Weight::Bold;
    pub const left: Align = Align::Left;
    pub const center: Align = Align::Center;
    pub const right: Align = Align::Right;
}

pub struct RectNode {
    rect: Rect,
    radii: Radii,
    paint: Option<Paint>,
    border: Option<(i32, Color)>,
    opacity: u8,
}

pub fn rect(rect: Rect) -> RectNode {
    RectNode { rect, radii: Radii::all(0), paint: None, border: None, opacity: 255 }
}

impl RectNode {
    pub fn radius(mut self, r: i32) -> Self {
        self.radii = Radii::all(r);
        self
    }

    pub fn radii(mut self, tl: i32, tr: i32, br: i32, bl: i32) -> Self {
        self.radii = Radii { tl, tr, br, bl };
        self
    }

    pub fn fill(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(paint.into());
        self
    }

    pub fn gradient(mut self, from: Color, to: Color) -> Self {
        self.paint = Some(Paint::Vertical(from, to));
        self
    }

    pub fn hgradient(mut self, from: Color, to: Color) -> Self {
        self.paint = Some(Paint::Horizontal(from, to));
        self
    }

    pub fn border(mut self, width: i32, color: Color) -> Self {
        self.border = Some((width, color));
        self
    }

    pub fn opacity(mut self, a: u8) -> Self {
        self.opacity = a;
        self
    }
}

impl Node for RectNode {
    fn draw(self, c: &mut Canvas) {
        c.faded(self.opacity, |c| {
            if let Some(p) = self.paint {
                c.fill_rounded(self.rect, self.radii, p);
            }
            if let Some((w, col)) = self.border {
                c.stroke_rounded(self.rect, self.radii, w, col);
            }
        });
    }
}

pub struct GlassNode(RectNode);

pub fn glass(r: Rect) -> GlassNode {
    GlassNode(rect(r))
}

impl GlassNode {
    pub fn radius(self, r: i32) -> Self {
        GlassNode(self.0.radius(r))
    }

    pub fn radii(self, tl: i32, tr: i32, br: i32, bl: i32) -> Self {
        GlassNode(self.0.radii(tl, tr, br, bl))
    }

    pub fn tint(self, c: Color) -> Self {
        GlassNode(self.0.fill(Paint::Glass(c)))
    }

    pub fn border(self, width: i32, color: Color) -> Self {
        GlassNode(self.0.border(width, color))
    }

    pub fn opacity(self, a: u8) -> Self {
        GlassNode(self.0.opacity(a))
    }
}

impl Node for GlassNode {
    fn draw(self, c: &mut Canvas) {
        self.0.draw(c)
    }
}

pub struct ShadowNode {
    rect: Rect,
    radius: i32,
    blur: i32,
    color: Color,
    dx: i32,
    dy: i32,
}

pub fn shadow(rect: Rect) -> ShadowNode {
    ShadowNode { rect, radius: 0, blur: 16, color: Color::rgba(0, 0, 0, 90), dx: 0, dy: 6 }
}

impl ShadowNode {
    pub fn radius(mut self, r: i32) -> Self {
        self.radius = r;
        self
    }

    pub fn blur(mut self, b: i32) -> Self {
        self.blur = b;
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }

    pub fn offset(mut self, dx: i32, dy: i32) -> Self {
        self.dx = dx;
        self.dy = dy;
        self
    }
}

impl Node for ShadowNode {
    fn draw(self, c: &mut Canvas) {
        c.shadow(self.rect, self.radius, self.blur, self.color, self.dx, self.dy);
    }
}

pub struct TextNode<'s> {
    s: &'s str,
    x: i32,
    y: i32,
    size: u16,
    weight: Weight,
    color: Color,
    align: Align,
    inside: Option<Rect>,
    max_width: Option<i32>,
}

pub fn text(s: &str) -> TextNode<'_> {
    TextNode {
        s,
        x: 0,
        y: 0,
        size: 13,
        weight: Weight::Regular,
        color: Color::WHITE,
        align: Align::Left,
        inside: None,
        max_width: None,
    }
}

impl<'s> TextNode<'s> {
    pub fn at(mut self, x: i32, y: i32) -> Self {
        self.x = x;
        self.y = y;
        self
    }

    pub fn size(mut self, size: u16) -> Self {
        self.size = size;
        self
    }

    pub fn weight(mut self, w: Weight) -> Self {
        self.weight = w;
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }

    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }

    pub fn inside(mut self, r: Rect) -> Self {
        self.inside = Some(r);
        self
    }

    pub fn max_width(mut self, w: i32) -> Self {
        self.max_width = Some(w);
        self
    }
}

impl Node for TextNode<'_> {
    fn draw(self, c: &mut Canvas) {
        let owned;
        let s = match self.max_width {
            Some(w) => {
                owned = text::ellipsize(self.s, self.size, self.weight, w);
                owned.as_str()
            }
            None => self.s,
        };
        match self.inside {
            Some(r) => {
                c.text_aligned(r, s, self.size, self.weight, self.color, self.align);
            }
            None => {
                c.text(self.x, self.y, s, self.size, self.weight, self.color);
            }
        }
    }
}

pub struct CircleNode {
    cx: i32,
    cy: i32,
    r: i32,
    paint: Option<Paint>,
    border: Option<(i32, Color)>,
}

pub fn circle(cx: i32, cy: i32, r: i32) -> CircleNode {
    CircleNode { cx, cy, r, paint: None, border: None }
}

impl CircleNode {
    pub fn fill(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(paint.into());
        self
    }

    pub fn border(mut self, width: i32, color: Color) -> Self {
        self.border = Some((width, color));
        self
    }
}

impl Node for CircleNode {
    fn draw(self, c: &mut Canvas) {
        let rect = Rect::new(self.cx - self.r, self.cy - self.r, 2 * self.r, 2 * self.r);
        if let Some(p) = self.paint {
            c.fill_rounded(rect, self.r, p);
        }
        if let Some((w, col)) = self.border {
            c.stroke_rounded(rect, self.r, w, col);
        }
    }
}

pub struct LineNode {
    from: (i32, i32),
    to: (i32, i32),
    width: i32,
    color: Color,
}

pub fn line(x0: i32, y0: i32, x1: i32, y1: i32) -> LineNode {
    LineNode { from: (x0, y0), to: (x1, y1), width: 1, color: Color::WHITE }
}

impl LineNode {
    pub fn width(mut self, w: i32) -> Self {
        self.width = w;
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }
}

impl Node for LineNode {
    fn draw(self, c: &mut Canvas) {
        c.line(self.from.0, self.from.1, self.to.0, self.to.1, self.width, self.color);
    }
}

pub struct MaskNode<'m> {
    mask: &'m Mask,
    x: i32,
    y: i32,
    paint: Paint,
}

pub fn mask(mask: &Mask) -> MaskNode<'_> {
    MaskNode { mask, x: 0, y: 0, paint: Paint::Solid(Color::WHITE) }
}

impl MaskNode<'_> {
    pub fn at(mut self, x: i32, y: i32) -> Self {
        self.x = x;
        self.y = y;
        self
    }

    pub fn center_in(mut self, r: Rect) -> Self {
        self.x = r.x + (r.w - self.mask.width) / 2;
        self.y = r.y + (r.h - self.mask.height) / 2;
        self
    }

    pub fn fill(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn gradient(mut self, from: Color, to: Color) -> Self {
        self.paint = Paint::Vertical(from, to);
        self
    }
}

impl Node for MaskNode<'_> {
    fn draw(self, c: &mut Canvas) {
        c.draw_mask(self.mask, self.x, self.y, self.paint);
    }
}

pub struct ImageNode<'i> {
    img: &'i Image,
    x: i32,
    y: i32,
}

pub fn image(img: &Image) -> ImageNode<'_> {
    ImageNode { img, x: 0, y: 0 }
}

impl ImageNode<'_> {
    pub fn at(mut self, x: i32, y: i32) -> Self {
        self.x = x;
        self.y = y;
        self
    }
}

impl Node for ImageNode<'_> {
    fn draw(self, c: &mut Canvas) {
        c.blit(self.img, self.x, self.y);
    }
}

pub struct ClipScope {
    rect: Rect,
}

pub fn clip(rect: Rect) -> ClipScope {
    ClipScope { rect }
}

impl Scope for ClipScope {
    fn scope(self, c: &mut Canvas, f: impl FnOnce(&mut Canvas)) {
        c.clipped(self.rect, f);
    }
}

pub struct LayerScope {
    opacity: u8,
}

pub fn layer() -> LayerScope {
    LayerScope { opacity: 255 }
}

impl LayerScope {
    pub fn opacity(mut self, a: u8) -> Self {
        self.opacity = a;
        self
    }
}

impl Scope for LayerScope {
    fn scope(self, c: &mut Canvas, f: impl FnOnce(&mut Canvas)) {
        c.faded(self.opacity, f);
    }
}
