use ab_glyph_rasterizer::{Point as RPoint, Rasterizer, point};
use alloc::vec::Vec;

use crate::image::Mask;

#[derive(Clone, Copy, Debug)]
enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Debug, Default)]
pub struct Path {
    cmds: Vec<Cmd>,
}

impl Path {
    pub fn new() -> Self {
        Path { cmds: Vec::new() }
    }

    pub fn move_to(mut self, x: f32, y: f32) -> Self {
        self.cmds.push(Cmd::Move(x, y));
        self
    }

    pub fn line_to(mut self, x: f32, y: f32) -> Self {
        self.cmds.push(Cmd::Line(x, y));
        self
    }

    pub fn quad_to(mut self, cx: f32, cy: f32, x: f32, y: f32) -> Self {
        self.cmds.push(Cmd::Quad(cx, cy, x, y));
        self
    }

    pub fn cubic_to(mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) -> Self {
        self.cmds.push(Cmd::Cubic(c1x, c1y, c2x, c2y, x, y));
        self
    }

    pub fn close(mut self) -> Self {
        self.cmds.push(Cmd::Close);
        self
    }

    pub fn polygon(points: &[(f32, f32)]) -> Self {
        let mut p = Path::new();
        for (i, &(x, y)) in points.iter().enumerate() {
            p = if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) };
        }
        p.close()
    }

    pub fn circle(cx: f32, cy: f32, r: f32) -> Self {
        let k = 0.552_284_8 * r;
        Path::new()
            .move_to(cx + r, cy)
            .cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r)
            .cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy)
            .cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r)
            .cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy)
            .close()
    }

    pub fn circle_rev(cx: f32, cy: f32, r: f32) -> Self {
        let k = 0.552_284_8 * r;
        Path::new()
            .move_to(cx + r, cy)
            .cubic_to(cx + r, cy - k, cx + k, cy - r, cx, cy - r)
            .cubic_to(cx - k, cy - r, cx - r, cy - k, cx - r, cy)
            .cubic_to(cx - r, cy + k, cx - k, cy + r, cx, cy + r)
            .cubic_to(cx + k, cy + r, cx + r, cy + k, cx + r, cy)
            .close()
    }

    pub fn ring(cx: f32, cy: f32, r: f32, width: f32) -> Self {
        Path::circle(cx, cy, r + width / 2.0).append(Path::circle_rev(cx, cy, r - width / 2.0))
    }

    pub fn stroke_line(x0: f32, y0: f32, x1: f32, y1: f32, width: f32) -> Self {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = libm::sqrtf(dx * dx + dy * dy).max(0.001);
        let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
        Path::polygon(&[(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)])
    }

    pub fn append(mut self, other: Path) -> Self {
        self.cmds.extend(other.cmds);
        self
    }

    pub fn rasterize(&self, width: i32, height: i32, scale: f32) -> Mask {
        let mut r = Rasterizer::new(width.max(1) as usize, height.max(1) as usize);
        let s = |x: f32, y: f32| -> RPoint { point(x * scale, y * scale) };
        let (mut start, mut cur) = (s(0.0, 0.0), s(0.0, 0.0));
        for cmd in &self.cmds {
            match *cmd {
                Cmd::Move(x, y) => {
                    if cur != start {
                        r.draw_line(cur, start);
                    }
                    start = s(x, y);
                    cur = start;
                }
                Cmd::Line(x, y) => {
                    let p = s(x, y);
                    r.draw_line(cur, p);
                    cur = p;
                }
                Cmd::Quad(cx, cy, x, y) => {
                    let p = s(x, y);
                    r.draw_quad(cur, s(cx, cy), p);
                    cur = p;
                }
                Cmd::Cubic(c1x, c1y, c2x, c2y, x, y) => {
                    let p = s(x, y);
                    r.draw_cubic(cur, s(c1x, c1y), s(c2x, c2y), p);
                    cur = p;
                }
                Cmd::Close => {
                    if cur != start {
                        r.draw_line(cur, start);
                    }
                    cur = start;
                }
            }
        }
        if cur != start {
            r.draw_line(cur, start);
        }
        let mut mask = Mask::new(width, height);
        r.for_each_pixel_2d(|x, y, a| {
            mask.data[(y as i32 * width + x as i32) as usize] = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        });
        mask
    }
}
