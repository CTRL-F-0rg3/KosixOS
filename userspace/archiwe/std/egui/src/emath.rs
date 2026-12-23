use std::ops::{Add, AddAssign, Div, Mul, Neg, RangeInclusive, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos2 {
    pub x: f32,
    pub y: f32,
}

pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

pub const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}

impl Vec2 {
    pub const ZERO: Vec2 = vec2(0.0, 0.0);
    pub const INFINITY: Vec2 = vec2(f32::INFINITY, f32::INFINITY);
    pub const X: Vec2 = vec2(1.0, 0.0);
    pub const Y: Vec2 = vec2(0.0, 1.0);

    pub const fn new(x: f32, y: f32) -> Vec2 {
        vec2(x, y)
    }

    pub const fn splat(v: f32) -> Vec2 {
        vec2(v, v)
    }

    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn normalized(self) -> Vec2 {
        let len = self.length();
        if len > 0.0 { self / len } else { self }
    }

    pub fn min(self, o: Vec2) -> Vec2 {
        vec2(self.x.min(o.x), self.y.min(o.y))
    }

    pub fn max(self, o: Vec2) -> Vec2 {
        vec2(self.x.max(o.x), self.y.max(o.y))
    }

    pub fn max_elem(self) -> f32 {
        self.x.max(self.y)
    }

    pub fn min_elem(self) -> f32 {
        self.x.min(self.y)
    }

    pub fn abs(self) -> Vec2 {
        vec2(self.x.abs(), self.y.abs())
    }

    pub fn round(self) -> Vec2 {
        vec2(self.x.round(), self.y.round())
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn at_least(self, min: Vec2) -> Vec2 {
        self.max(min)
    }

    pub fn at_most(self, max: Vec2) -> Vec2 {
        self.min(max)
    }

    pub fn rot90(self) -> Vec2 {
        vec2(self.y, -self.x)
    }

    pub fn angled(angle: f32) -> Vec2 {
        vec2(angle.cos(), angle.sin())
    }
}

impl Pos2 {
    pub const ZERO: Pos2 = pos2(0.0, 0.0);

    pub const fn new(x: f32, y: f32) -> Pos2 {
        pos2(x, y)
    }

    pub fn to_vec2(self) -> Vec2 {
        vec2(self.x, self.y)
    }

    pub fn distance(self, o: Pos2) -> f32 {
        (self - o).length()
    }

    pub fn min(self, o: Pos2) -> Pos2 {
        pos2(self.x.min(o.x), self.y.min(o.y))
    }

    pub fn max(self, o: Pos2) -> Pos2 {
        pos2(self.x.max(o.x), self.y.max(o.y))
    }

    pub fn round(self) -> Pos2 {
        pos2(self.x.round(), self.y.round())
    }

    pub fn clamp(self, min: Pos2, max: Pos2) -> Pos2 {
        pos2(self.x.clamp(min.x, max.x.max(min.x)), self.y.clamp(min.y, max.y.max(min.y)))
    }
}

macro_rules! arith {
    ($t:ty) => {
        impl Mul<f32> for $t {
            type Output = $t;
            fn mul(self, k: f32) -> $t {
                Self { x: self.x * k, y: self.y * k }
            }
        }
        impl Div<f32> for $t {
            type Output = $t;
            fn div(self, k: f32) -> $t {
                Self { x: self.x / k, y: self.y / k }
            }
        }
        impl From<[f32; 2]> for $t {
            fn from(v: [f32; 2]) -> $t {
                Self { x: v[0], y: v[1] }
            }
        }
        impl From<(f32, f32)> for $t {
            fn from(v: (f32, f32)) -> $t {
                Self { x: v.0, y: v.1 }
            }
        }
    };
}
arith!(Vec2);
arith!(Pos2);

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        vec2(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        vec2(self.x - o.x, self.y - o.y)
    }
}

impl Mul<Vec2> for Vec2 {
    type Output = Vec2;
    fn mul(self, o: Vec2) -> Vec2 {
        vec2(self.x * o.x, self.y * o.y)
    }
}

impl Mul<Vec2> for f32 {
    type Output = Vec2;
    fn mul(self, v: Vec2) -> Vec2 {
        v * self
    }
}

impl Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 {
        vec2(-self.x, -self.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, o: Vec2) {
        *self = *self + o;
    }
}

impl SubAssign for Vec2 {
    fn sub_assign(&mut self, o: Vec2) {
        *self = *self - o;
    }
}

impl Add<Vec2> for Pos2 {
    type Output = Pos2;
    fn add(self, v: Vec2) -> Pos2 {
        pos2(self.x + v.x, self.y + v.y)
    }
}

impl Sub<Vec2> for Pos2 {
    type Output = Pos2;
    fn sub(self, v: Vec2) -> Pos2 {
        pos2(self.x - v.x, self.y - v.y)
    }
}

impl Sub for Pos2 {
    type Output = Vec2;
    fn sub(self, o: Pos2) -> Vec2 {
        vec2(self.x - o.x, self.y - o.y)
    }
}

impl AddAssign<Vec2> for Pos2 {
    fn add_assign(&mut self, v: Vec2) {
        *self = *self + v;
    }
}

impl SubAssign<Vec2> for Pos2 {
    fn sub_assign(&mut self, v: Vec2) {
        *self = *self - v;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rangef {
    pub min: f32,
    pub max: f32,
}

impl Rangef {
    pub const fn new(min: f32, max: f32) -> Rangef {
        Rangef { min, max }
    }

    pub fn span(&self) -> f32 {
        self.max - self.min
    }

    pub fn contains(&self, v: f32) -> bool {
        self.min <= v && v <= self.max
    }

    pub fn clamp(&self, v: f32) -> f32 {
        v.clamp(self.min, self.max.max(self.min))
    }
}

impl From<RangeInclusive<f32>> for Rangef {
    fn from(r: RangeInclusive<f32>) -> Rangef {
        Rangef::new(*r.start(), *r.end())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}

impl Rect {
    pub const NOTHING: Rect = Rect { min: pos2(f32::INFINITY, f32::INFINITY), max: pos2(-f32::INFINITY, -f32::INFINITY) };
    pub const EVERYTHING: Rect = Rect { min: pos2(-f32::INFINITY, -f32::INFINITY), max: pos2(f32::INFINITY, f32::INFINITY) };
    pub const ZERO: Rect = Rect { min: Pos2::ZERO, max: Pos2::ZERO };

    pub const fn from_min_max(min: Pos2, max: Pos2) -> Rect {
        Rect { min, max }
    }

    pub fn from_min_size(min: Pos2, size: Vec2) -> Rect {
        Rect { min, max: min + size }
    }

    pub fn from_center_size(center: Pos2, size: Vec2) -> Rect {
        Rect { min: center - size * 0.5, max: center + size * 0.5 }
    }

    pub fn from_two_pos(a: Pos2, b: Pos2) -> Rect {
        Rect { min: a.min(b), max: a.max(b) }
    }

    pub fn from_pos(p: Pos2) -> Rect {
        Rect { min: p, max: p }
    }

    pub fn from_x_y_ranges(x: impl Into<Rangef>, y: impl Into<Rangef>) -> Rect {
        let (x, y) = (x.into(), y.into());
        Rect { min: pos2(x.min, y.min), max: pos2(x.max, y.max) }
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    pub fn area(&self) -> f32 {
        self.width() * self.height()
    }

    pub fn center(&self) -> Pos2 {
        pos2((self.min.x + self.max.x) * 0.5, (self.min.y + self.max.y) * 0.5)
    }

    pub fn left(&self) -> f32 {
        self.min.x
    }

    pub fn right(&self) -> f32 {
        self.max.x
    }

    pub fn top(&self) -> f32 {
        self.min.y
    }

    pub fn bottom(&self) -> f32 {
        self.max.y
    }

    pub fn left_top(&self) -> Pos2 {
        self.min
    }

    pub fn right_top(&self) -> Pos2 {
        pos2(self.max.x, self.min.y)
    }

    pub fn left_bottom(&self) -> Pos2 {
        pos2(self.min.x, self.max.y)
    }

    pub fn right_bottom(&self) -> Pos2 {
        self.max
    }

    pub fn center_top(&self) -> Pos2 {
        pos2(self.center().x, self.min.y)
    }

    pub fn center_bottom(&self) -> Pos2 {
        pos2(self.center().x, self.max.y)
    }

    pub fn left_center(&self) -> Pos2 {
        pos2(self.min.x, self.center().y)
    }

    pub fn right_center(&self) -> Pos2 {
        pos2(self.max.x, self.center().y)
    }

    pub fn x_range(&self) -> Rangef {
        Rangef::new(self.min.x, self.max.x)
    }

    pub fn y_range(&self) -> Rangef {
        Rangef::new(self.min.y, self.max.y)
    }

    pub fn is_positive(&self) -> bool {
        self.min.x < self.max.x && self.min.y < self.max.y
    }

    pub fn is_finite(&self) -> bool {
        self.min.x.is_finite() && self.min.y.is_finite() && self.max.x.is_finite() && self.max.y.is_finite()
    }

    pub fn contains(&self, p: Pos2) -> bool {
        self.min.x <= p.x && p.x < self.max.x && self.min.y <= p.y && p.y < self.max.y
    }

    pub fn contains_rect(&self, o: Rect) -> bool {
        self.min.x <= o.min.x && self.min.y <= o.min.y && o.max.x <= self.max.x && o.max.y <= self.max.y
    }

    pub fn intersects(&self, o: Rect) -> bool {
        self.min.x < o.max.x && o.min.x < self.max.x && self.min.y < o.max.y && o.min.y < self.max.y
    }

    pub fn intersect(&self, o: Rect) -> Rect {
        Rect { min: self.min.max(o.min), max: self.max.min(o.max) }
    }

    pub fn union(&self, o: Rect) -> Rect {
        Rect { min: self.min.min(o.min), max: self.max.max(o.max) }
    }

    pub fn shrink(&self, d: f32) -> Rect {
        self.shrink2(Vec2::splat(d))
    }

    pub fn shrink2(&self, d: Vec2) -> Rect {
        Rect { min: self.min + d, max: self.max - d }
    }

    pub fn expand(&self, d: f32) -> Rect {
        self.shrink(-d)
    }

    pub fn expand2(&self, d: Vec2) -> Rect {
        self.shrink2(-d)
    }

    pub fn translate(&self, v: Vec2) -> Rect {
        Rect { min: self.min + v, max: self.max + v }
    }

    pub fn clamp(&self, p: Pos2) -> Pos2 {
        p.clamp(self.min, self.max)
    }

    pub fn extend_with(&mut self, p: Pos2) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn set_width(&mut self, w: f32) {
        self.max.x = self.min.x + w;
    }

    pub fn set_height(&mut self, h: f32) {
        self.max.y = self.min.y + h;
    }

    pub fn set_left(&mut self, v: f32) {
        self.min.x = v;
    }

    pub fn set_right(&mut self, v: f32) {
        self.max.x = v;
    }

    pub fn set_top(&mut self, v: f32) {
        self.min.y = v;
    }

    pub fn set_bottom(&mut self, v: f32) {
        self.max.y = v;
    }

    pub fn with_min_x(mut self, v: f32) -> Rect {
        self.min.x = v;
        self
    }

    pub fn with_max_x(mut self, v: f32) -> Rect {
        self.max.x = v;
        self
    }

    pub fn with_min_y(mut self, v: f32) -> Rect {
        self.min.y = v;
        self
    }

    pub fn with_max_y(mut self, v: f32) -> Rect {
        self.max.y = v;
        self
    }

    pub fn split_left_right_at_x(&self, x: f32) -> (Rect, Rect) {
        (self.with_max_x(x), self.with_min_x(x))
    }

    pub fn split_top_bottom_at_y(&self, y: f32) -> (Rect, Rect) {
        (self.with_max_y(y), self.with_min_y(y))
    }

    pub fn lerp_inside(&self, t: Vec2) -> Pos2 {
        pos2(lerp(self.min.x..=self.max.x, t.x), lerp(self.min.y..=self.max.y, t.y))
    }

    /// Integer pixel rectangle for the vise rasterizer.
    pub fn to_vise(&self) -> vise::Rect {
        let x0 = self.min.x.round() as i32;
        let y0 = self.min.y.round() as i32;
        let x1 = self.max.x.round() as i32;
        let y1 = self.max.y.round() as i32;
        vise::Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }

    pub fn from_vise(r: vise::Rect) -> Rect {
        Rect::from_min_size(pos2(r.x as f32, r.y as f32), vec2(r.w as f32, r.h as f32))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Align {
    #[default]
    Min,
    Center,
    Max,
}

impl Align {
    pub const LEFT: Align = Align::Min;
    pub const RIGHT: Align = Align::Max;
    pub const TOP: Align = Align::Min;
    pub const BOTTOM: Align = Align::Max;

    pub fn to_factor(self) -> f32 {
        match self {
            Align::Min => 0.0,
            Align::Center => 0.5,
            Align::Max => 1.0,
        }
    }

    /// Start of a span of `size` placed inside `range`.
    pub fn align_size_within_range(self, size: f32, range: Rangef) -> Rangef {
        let min = match self {
            Align::Min => range.min,
            Align::Center => range.min + (range.span() - size) * 0.5,
            Align::Max => range.max - size,
        };
        Rangef::new(min, min + size)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Align2(pub [Align; 2]);

impl Align2 {
    pub const LEFT_TOP: Align2 = Align2([Align::Min, Align::Min]);
    pub const LEFT_CENTER: Align2 = Align2([Align::Min, Align::Center]);
    pub const LEFT_BOTTOM: Align2 = Align2([Align::Min, Align::Max]);
    pub const CENTER_TOP: Align2 = Align2([Align::Center, Align::Min]);
    pub const CENTER_CENTER: Align2 = Align2([Align::Center, Align::Center]);
    pub const CENTER_BOTTOM: Align2 = Align2([Align::Center, Align::Max]);
    pub const RIGHT_TOP: Align2 = Align2([Align::Max, Align::Min]);
    pub const RIGHT_CENTER: Align2 = Align2([Align::Max, Align::Center]);
    pub const RIGHT_BOTTOM: Align2 = Align2([Align::Max, Align::Max]);

    pub fn x(self) -> Align {
        self.0[0]
    }

    pub fn y(self) -> Align {
        self.0[1]
    }

    pub fn align_size_within_rect(self, size: Vec2, rect: Rect) -> Rect {
        let x = self.x().align_size_within_range(size.x, rect.x_range());
        let y = self.y().align_size_within_range(size.y, rect.y_range());
        Rect::from_x_y_ranges(x, y)
    }

    /// The rectangle of `size` whose anchor point is `pos`.
    pub fn anchor_size(self, pos: Pos2, size: Vec2) -> Rect {
        let min = pos2(pos.x - size.x * self.x().to_factor(), pos.y - size.y * self.y().to_factor());
        Rect::from_min_size(min, size)
    }

    pub fn pos_in_rect(self, rect: &Rect) -> Pos2 {
        rect.lerp_inside(vec2(self.x().to_factor(), self.y().to_factor()))
    }
}

pub fn lerp(range: RangeInclusive<f32>, t: f32) -> f32 {
    range.start() + (range.end() - range.start()) * t
}

pub fn remap(x: f32, from: RangeInclusive<f32>, to: RangeInclusive<f32>) -> f32 {
    let span = from.end() - from.start();
    let t = if span == 0.0 { 0.0 } else { (x - from.start()) / span };
    lerp(to, t)
}

pub fn remap_clamp(x: f32, from: RangeInclusive<f32>, to: RangeInclusive<f32>) -> f32 {
    let span = from.end() - from.start();
    let t = if span == 0.0 { 0.0 } else { ((x - from.start()) / span).clamp(0.0, 1.0) };
    lerp(to, t)
}

/// Numbers a slider or drag value can edit.
pub trait Numeric: Clone + Copy + PartialEq + PartialOrd + 'static {
    const INTEGRAL: bool;
    fn to_f64(self) -> f64;
    fn from_f64(v: f64) -> Self;
}

macro_rules! numeric {
    ($integral:expr, $($t:ty),*) => {$(
        impl Numeric for $t {
            const INTEGRAL: bool = $integral;
            fn to_f64(self) -> f64 {
                self as f64
            }
            fn from_f64(v: f64) -> Self {
                if $integral { v.round() as $t } else { v as $t }
            }
        }
    )*};
}
numeric!(false, f32, f64);
numeric!(true, i8, u8, i16, u16, i32, u32, i64, u64, isize, usize);
