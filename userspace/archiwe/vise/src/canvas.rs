use crate::color::{Color, blend, mul_alpha, over};
use crate::corner::Shape;
use crate::geom::{Radii, Rect};
use crate::image::{Image, Mask};
use crate::path::Path;
use crate::shadow::shadow_mask;
use crate::text::{self, Align, Weight};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Solid(Color),
    Vertical(Color, Color),
    Horizontal(Color, Color),
    Glass(Color),
    Tri { vertical: bool, from: Color, mid: Color, to: Color, at: u8 },
}

fn tri(from: Color, mid: Color, to: Color, at: u8, t: i32) -> Color {
    let at = (at as i32).clamp(1, 254);
    if t <= at {
        from.mix(mid, (t * 255 / at) as u8)
    } else {
        mid.mix(to, ((t - at) * 255 / (255 - at)) as u8)
    }
}

fn progress(pos: i32, start: i32, len: i32) -> i32 {
    if len <= 1 { 0 } else { ((pos - start) * 255 / (len - 1)).clamp(0, 255) }
}

impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Paint::Solid(c)
    }
}

pub struct Canvas<'a> {
    px: &'a mut [u32],
    width: i32,
    height: i32,
    clip: Rect,
    backdrop: Option<&'a Image>,
    alpha: u8,
    layer: bool,
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], width: i32, height: i32) -> Self {
        Canvas { px, width, height, clip: Rect::new(0, 0, width, height), backdrop: None, alpha: 255, layer: false }
    }

    pub fn layer(mut self) -> Self {
        self.layer = true;
        self
    }

    pub fn row_mut(&mut self, y: i32, x: i32, w: i32) -> &mut [u32] {
        let base = (y * self.width + x) as usize;
        &mut self.px[base..base + w as usize]
    }

    pub fn clear(&mut self, rect: Rect) {
        let area = rect.intersect(&self.clip);
        for y in area.y..area.bottom() {
            let base = (y * self.width) as usize;
            self.px[base + area.x as usize..base + area.right() as usize].fill(0);
        }
    }

    pub fn blit_raw(&mut self, src: &[u32], stride: usize, rect: Rect) {
        let area = rect.intersect(&self.clip);
        for py in area.y..area.bottom() {
            let base = (py * self.width) as usize;
            let row = (py - rect.y) as usize * stride;
            for px in area.x..area.right() {
                let Some(&c) = src.get(row + (px - rect.x) as usize) else { return };
                self.put(base + px as usize, c, 255);
            }
        }
    }

    pub fn with_backdrop(mut self, backdrop: &'a Image) -> Self {
        if backdrop.width == self.width && backdrop.height == self.height {
            self.backdrop = Some(backdrop);
        }
        self
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub fn clip(&self) -> Rect {
        self.clip
    }

    pub fn alpha(&self) -> u8 {
        self.alpha
    }

    pub fn clipped<R>(&mut self, rect: Rect, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.clip;
        self.clip = old.intersect(&rect);
        let r = f(self);
        self.clip = old;
        r
    }

    pub fn push_clip(&mut self, rect: Rect) -> Rect {
        let old = self.clip;
        self.clip = old.intersect(&rect);
        old
    }

    pub fn restore_clip(&mut self, clip: Rect) {
        self.clip = clip;
    }

    pub fn push_alpha(&mut self, alpha: u8) -> u8 {
        let old = self.alpha;
        self.alpha = mul_alpha(old as u32, alpha as u32) as u8;
        old
    }

    pub fn restore_alpha(&mut self, alpha: u8) {
        self.alpha = alpha;
    }

    pub fn faded<R>(&mut self, alpha: u8, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.alpha;
        self.alpha = mul_alpha(old as u32, alpha as u32) as u8;
        let r = f(self);
        self.alpha = old;
        r
    }

    #[inline(always)]
    fn put(&mut self, idx: usize, color: u32, cov: u32) {
        let a = mul_alpha(mul_alpha(color >> 24, cov), self.alpha as u32);
        if a >= 255 {
            self.px[idx] = color | 0xFF00_0000;
        } else if a > 0 {
            self.px[idx] = if self.layer { over(self.px[idx], color, a) } else { blend(self.px[idx], color, a) };
        }
    }

    #[inline(always)]
    fn glass_at(&self, x: i32, y: i32, tint: Color) -> u32 {
        match self.backdrop {
            Some(b) => blend(b.at(x, y), tint.0, tint.a() as u32),
            None => tint.0 | 0xFF00_0000,
        }
    }

    fn row_paint(paint: &Paint, rect: &Rect, y: i32) -> Paint {
        match *paint {
            Paint::Vertical(a, b) => Paint::Solid(a.mix(b, progress(y, rect.y, rect.h) as u8)),
            Paint::Tri { vertical: true, from, mid, to, at } => Paint::Solid(tri(from, mid, to, at, progress(y, rect.y, rect.h))),
            p => p,
        }
    }

    #[inline(always)]
    fn color_at(&self, paint: &Paint, rect: &Rect, x: i32, y: i32) -> u32 {
        match *paint {
            Paint::Solid(c) => c.0,
            Paint::Horizontal(a, b) => a.mix(b, progress(x, rect.x, rect.w) as u8).0,
            Paint::Tri { from, mid, to, at, .. } => tri(from, mid, to, at, progress(x, rect.x, rect.w)).0,
            Paint::Glass(tint) => self.glass_at(x, y, tint),
            Paint::Vertical(a, _) => a.0,
        }
    }

    pub fn fill_shape(&mut self, shape: &Shape, paint: Paint) {
        let area = shape.rect.intersect(&self.clip);
        if area.is_empty() {
            return;
        }
        for y in area.y..area.bottom() {
            let row = Self::row_paint(&paint, &shape.rect, y);
            let base = (y * self.width) as usize;
            let band = shape.row_band(y);
            if let (Paint::Solid(c), false) = (row, band)
                && c.a() == 255 && self.alpha == 255 {
                    self.px[base + area.x as usize..base + area.right() as usize].fill(c.0);
                    continue;
                }
            for x in area.x..area.right() {
                let cov = if band { shape.coverage(x, y) } else { 255 };
                if cov > 0 {
                    let color = self.color_at(&row, &shape.rect, x, y);
                    self.put(base + x as usize, color, cov);
                }
            }
        }
    }

    pub fn fill_rect(&mut self, rect: Rect, paint: impl Into<Paint>) {
        self.fill_shape(&Shape::new(rect, Radii::all(0)), paint.into());
    }

    pub fn fill_rounded(&mut self, rect: Rect, radii: impl Into<Radii>, paint: impl Into<Paint>) {
        self.fill_shape(&Shape::new(rect, radii.into()), paint.into());
    }

    pub fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, paint: impl Into<Paint>) {
        self.fill_rounded(Rect::new(cx - r, cy - r, 2 * r, 2 * r), r, paint);
    }

    pub fn stroke_rounded(&mut self, rect: Rect, radii: impl Into<Radii>, width: i32, color: Color) {
        let outer = Shape::new(rect, radii.into());
        let inner = Shape::new(rect.inset(width), outer.radii.shrink(width));
        let area = rect.intersect(&self.clip);
        if area.is_empty() || width <= 0 {
            return;
        }
        let band = width + outer.radii.max();
        for y in area.y..area.bottom() {
            let base = (y * self.width) as usize;
            let full = y < rect.y + band || y >= rect.bottom() - band;
            let draw = |c: &mut Self, x: i32| {
                let cov = outer.coverage(x, y).saturating_sub(inner.coverage(x, y));
                if cov > 0 {
                    c.put(base + x as usize, color.0, cov);
                }
            };
            if full {
                for x in area.x..area.right() {
                    draw(self, x);
                }
            } else {
                for x in area.x..area.right().min(rect.x + band) {
                    draw(self, x);
                }
                for x in area.x.max(rect.right() - band)..area.right() {
                    draw(self, x);
                }
            }
        }
    }

    pub fn shadow(&mut self, rect: Rect, radius: i32, blur: i32, color: Color, dx: i32, dy: i32) {
        if blur <= 0 || color.a() == 0 {
            return;
        }
        let sm = shadow_mask(radius, blur);
        let src = rect.offset(dx, dy).outset(sm.pad);
        let area = src.intersect(&self.clip);
        if area.is_empty() {
            return;
        }
        let shape = Shape::new(rect, Radii::all(radius));
        let size = sm.mask.width;
        let edge = sm.pad + radius + 2;
        let map = |p: i32, start: i32, len: i32| -> i32 {
            let local = p - start;
            if local < edge {
                local
            } else if local >= len - edge {
                size - (len - local)
            } else {
                size / 2
            }
        };
        for y in area.y..area.bottom() {
            let my = map(y, src.y, src.h);
            let base = (y * self.width) as usize;
            let inside_row = y >= rect.y + radius && y < rect.bottom() - radius;
            for x in area.x..area.right() {
                if inside_row && x >= rect.x && x < rect.right() {
                    continue;
                }
                let mx = map(x, src.x, src.w);
                let m = sm.mask.at(mx, my) as u32;
                let cut = 255 - shape.coverage(x, y);
                let a = mul_alpha(mul_alpha(m, color.a() as u32), cut);
                if a > 0 {
                    self.put(base + x as usize, color.with_alpha(255).0, a);
                }
            }
        }
    }

    pub fn draw_mask(&mut self, mask: &Mask, x: i32, y: i32, paint: impl Into<Paint>) {
        let paint = paint.into();
        let rect = Rect::new(x, y, mask.width, mask.height);
        let area = rect.intersect(&self.clip);
        for py in area.y..area.bottom() {
            let row = Self::row_paint(&paint, &rect, py);
            let base = (py * self.width) as usize;
            for px in area.x..area.right() {
                let m = mask.at(px - x, py - y) as u32;
                if m > 0 {
                    let color = self.color_at(&row, &rect, px, py);
                    self.put(base + px as usize, color, m);
                }
            }
        }
    }

    pub fn blit(&mut self, img: &Image, x: i32, y: i32) {
        let rect = Rect::new(x, y, img.width, img.height);
        let area = rect.intersect(&self.clip);
        for py in area.y..area.bottom() {
            let base = (py * self.width) as usize;
            for px in area.x..area.right() {
                let c = img.at(px - x, py - y);
                self.put(base + px as usize, c, 255);
            }
        }
    }

    /// Draws the `src` part of `img` scaled into `dst` (nearest neighbour), multiplied by `tint`.
    pub fn draw_image(&mut self, img: &Image, src: Rect, dst: Rect, tint: Color) {
        let area = dst.intersect(&self.clip);
        if area.is_empty() || src.is_empty() || img.width <= 0 || img.height <= 0 {
            return;
        }
        let plain = tint == Color::WHITE;
        if plain && src.w == dst.w && src.h == dst.h {
            for py in area.y..area.bottom() {
                let (sy, base) = (src.y + py - dst.y, (py * self.width) as usize);
                if sy < 0 || sy >= img.height {
                    continue;
                }
                for px in area.x..area.right() {
                    let sx = src.x + px - dst.x;
                    if (0..img.width).contains(&sx) {
                        self.put(base + px as usize, img.at(sx, sy), 255);
                    }
                }
            }
            return;
        }
        let mul = |c: u32, s: u32, t: u8| (((c >> s) & 0xFF) * t as u32 / 255) << s;
        for py in area.y..area.bottom() {
            let sy = (src.y + ((py - dst.y) as i64 * src.h as i64 / dst.h as i64) as i32).clamp(0, img.height - 1);
            let base = (py * self.width) as usize;
            for px in area.x..area.right() {
                let sx = (src.x + ((px - dst.x) as i64 * src.w as i64 / dst.w as i64) as i32).clamp(0, img.width - 1);
                let mut c = img.at(sx, sy);
                if !plain {
                    c = mul(c, 24, tint.a()) | mul(c, 16, tint.r()) | mul(c, 8, tint.g()) | mul(c, 0, tint.b());
                }
                self.put(base + px as usize, c, 255);
            }
        }
    }

    pub fn blit_region(&mut self, img: &Image, region: Rect) {
        let area = region.intersect(&self.clip).intersect(&Rect::new(0, 0, img.width, img.height));
        if self.alpha == 255 {
            for py in area.y..area.bottom() {
                let d = (py * self.width + area.x) as usize;
                let s = (py * img.width + area.x) as usize;
                self.px[d..d + area.w as usize].copy_from_slice(&img.pixels[s..s + area.w as usize]);
            }
        } else {
            self.blit(img, 0, 0);
        }
    }

    pub fn fill_path(&mut self, path: &Path, x: i32, y: i32, w: i32, h: i32, paint: impl Into<Paint>) {
        let rect = Rect::new(x, y, w, h);
        if rect.intersect(&self.clip).is_empty() {
            return;
        }
        let mask = path.rasterize(w, h, 1.0);
        self.draw_mask(&mask, x, y, paint);
    }

    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, width: i32, color: Color) {
        let pad = width + 1;
        let (bx, by) = (x0.min(x1) - pad, y0.min(y1) - pad);
        let (bw, bh) = ((x1 - x0).abs() + 2 * pad, (y1 - y0).abs() + 2 * pad);
        let path = Path::stroke_line((x0 - bx) as f32, (y0 - by) as f32, (x1 - bx) as f32, (y1 - by) as f32, width as f32);
        self.fill_path(&path, bx, by, bw, bh, color);
    }

    pub fn text(&mut self, x: i32, y: i32, s: &str, size: u16, weight: Weight, color: Color) -> i32 {
        let m = text::metrics(size, weight);
        let line = Rect::new(x - size as i32, y, 0, m.height);
        if line.y > self.clip.bottom() || line.bottom() < self.clip.y || x > self.clip.right() {
            return text::measure(s, size, weight);
        }
        let baseline = y + m.ascent;
        let clip = self.clip;
        text::layout(s, size, weight, |id, off| {
            text::with_glyph(weight, id, size, |g| {
                let gx = x + off + g.left;
                let gy = baseline + g.top;
                if Rect::new(gx, gy, g.mask.width, g.mask.height).intersects(&clip) {
                    self.draw_mask(&g.mask, gx, gy, color);
                }
            })
        })
    }

    pub fn text_aligned(&mut self, rect: Rect, s: &str, size: u16, weight: Weight, color: Color, align: Align) -> i32 {
        let w = text::measure(s, size, weight);
        let h = text::metrics(size, weight).height;
        let x = match align {
            Align::Left => rect.x,
            Align::Center => rect.x + (rect.w - w) / 2,
            Align::Right => rect.right() - w,
        };
        self.text(x, rect.y + (rect.h - h) / 2, s, size, weight, color)
    }
}
