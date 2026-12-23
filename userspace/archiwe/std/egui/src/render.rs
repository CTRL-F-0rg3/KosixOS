//! Draws egui shapes straight into a vise canvas, no tessellation.

use vise::{Canvas, Color, Path};

use crate::context::Context;
use crate::emath::{Pos2, Rect};
use crate::shape::{ClippedShape, Shape};
use crate::style::Stroke;

fn px(v: f32) -> i32 {
    v.round() as i32
}

fn width(s: &Stroke) -> i32 {
    (s.width.round() as i32).max(1)
}

fn line(c: &mut Canvas, a: Pos2, b: Pos2, s: &Stroke) {
    let color = Color::from(s.color);
    let w = width(s);
    if (a.x - b.x).abs() < 0.01 || (a.y - b.y).abs() < 0.01 {
        let r = Rect::from_two_pos(a, b);
        let half = w as f32 * 0.5;
        let r = if (a.x - b.x).abs() < 0.01 { Rect::from_min_max(Pos2::new(r.min.x - half, r.min.y), Pos2::new(r.min.x + half, r.max.y)) } else { Rect::from_min_max(Pos2::new(r.min.x, r.min.y - half), Pos2::new(r.max.x, r.min.y + half)) };
        let v = r.to_vise();
        let v = if v.w == 0 { vise::Rect::new(v.x, v.y, w, v.h) } else if v.h == 0 { vise::Rect::new(v.x, v.y, v.w, w) } else { v };
        c.fill_rect(v, color);
    } else {
        c.line(px(a.x), px(a.y), px(b.x), px(b.y), w, color);
    }
}

fn polygon(c: &mut Canvas, points: &[Pos2], color: Color) {
    let bounds = points.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_pos(*p)));
    if !bounds.is_finite() {
        return;
    }
    let (x, y) = (bounds.min.x.floor() as i32 - 1, bounds.min.y.floor() as i32 - 1);
    let (w, h) = ((bounds.width()).ceil() as i32 + 3, (bounds.height()).ceil() as i32 + 3);
    let local: std::vec::Vec<(f32, f32)> = points.iter().map(|p| (p.x - x as f32, p.y - y as f32)).collect();
    c.fill_path(&Path::polygon(&local), x, y, w, h, color);
}

fn paint_shape(ctx: &Context, c: &mut Canvas, shape: &Shape) {
    match shape {
        Shape::Noop => {}
        Shape::Vec(v) => {
            for s in v {
                paint_shape(ctx, c, s);
            }
        }
        Shape::Rect { rect, corner_radius, fill, stroke } => {
            let r = rect.to_vise();
            let radii = corner_radius.to_vise();
            if fill.a() > 0 {
                c.fill_rounded(r, radii, Color::from(*fill));
            }
            if !stroke.is_empty() {
                c.stroke_rounded(r, radii, width(stroke), Color::from(stroke.color));
            }
        }
        Shape::Circle { center, radius, fill, stroke } => {
            if fill.a() > 0 {
                let d = (radius * 2.0).round() as i32;
                let x = px(center.x - radius);
                let y = px(center.y - radius);
                c.fill_rounded(vise::Rect::new(x, y, d, d), d / 2, Color::from(*fill));
            }
            if !stroke.is_empty() {
                let r = radius + stroke.width * 0.5;
                let (x, y) = ((center.x - r).floor() as i32 - 1, (center.y - r).floor() as i32 - 1);
                let size = (r * 2.0).ceil() as i32 + 3;
                let path = Path::ring(center.x - x as f32, center.y - y as f32, r, stroke.width);
                c.fill_path(&path, x, y, size, size, Color::from(stroke.color));
            }
        }
        Shape::LineSegment { points, stroke } => {
            if !stroke.is_empty() {
                line(c, points[0], points[1], stroke);
            }
        }
        Shape::Path { points, closed, fill, stroke } => {
            if points.len() >= 3 && fill.a() > 0 {
                polygon(c, points, Color::from(*fill));
            }
            if !stroke.is_empty() {
                for w in points.windows(2) {
                    line(c, w[0], w[1], stroke);
                }
                if *closed && points.len() > 2 {
                    line(c, points[points.len() - 1], points[0], stroke);
                }
            }
        }
        Shape::Text { pos, galley, color } => {
            let f = galley.format;
            let color = Color::from(color.unwrap_or(f.color));
            for row in &galley.rows {
                if row.text.is_empty() {
                    continue;
                }
                c.text(px(pos.x + row.rect.min.x), px(pos.y + row.rect.min.y), &row.text, f.size(), f.weight(), color);
            }
        }
        Shape::Shadow { rect, corner_radius, shadow } => {
            let r = rect.to_vise();
            let radius = (corner_radius.nw.max(corner_radius.ne)).round() as i32;
            c.shadow(r, radius, px(shadow.blur).max(1), Color::from(shadow.color), px(shadow.offset.x), px(shadow.offset.y));
        }
        Shape::Image { texture, rect, uv, tint } => {
            if let Some(img) = ctx.texture(*texture) {
                let (w, h) = (img.width as f32, img.height as f32);
                let src = Rect::from_min_max(Pos2::new(uv.min.x * w, uv.min.y * h), Pos2::new(uv.max.x * w, uv.max.y * h)).to_vise();
                c.draw_image(&img, src, rect.to_vise(), Color::from(*tint));
            }
        }
        Shape::Icon { icon, rect, color } => {
            sys_widgets::icons::draw_icon(c, *icon, rect.to_vise(), Color::from(*color));
        }
    }
}

/// Paints one frame's shapes in order, each inside its clip rectangle.
pub fn paint(ctx: &Context, shapes: &[ClippedShape], canvas: &mut Canvas) {
    for s in shapes {
        let clip = s.clip_rect.to_vise_clip();
        if clip.is_empty() {
            continue;
        }
        let old = canvas.push_clip(clip);
        paint_shape(ctx, canvas, &s.shape);
        canvas.restore_clip(old);
    }
}

trait ClipExt {
    fn to_vise_clip(&self) -> vise::Rect;
}

impl ClipExt for Rect {
    fn to_vise_clip(&self) -> vise::Rect {
        let c = |v: f32| if v.is_finite() { v.clamp(-1.0e6, 1.0e6) } else if v > 0.0 { 1.0e6 } else { -1.0e6 };
        Rect::from_min_max(Pos2::new(c(self.min.x), c(self.min.y)), Pos2::new(c(self.max.x), c(self.max.y))).to_vise()
    }
}
