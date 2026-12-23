#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Point { x, y }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    pub const fn right(&self) -> i32 {
        self.x + self.w
    }

    pub const fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub const fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        Rect::new(x, y, (r - x).max(0), (b - y).max(0))
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        !self.intersect(o).is_empty()
    }

    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }

    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2 * d).max(0), (self.h - 2 * d).max(0))
    }

    pub fn inset_x(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y, (self.w - 2 * d).max(0), self.h)
    }

    pub fn with_w(&self, w: i32) -> Rect {
        Rect::new(self.x, self.y, w.min(self.w), self.h)
    }

    pub fn with_h(&self, h: i32) -> Rect {
        Rect::new(self.x, self.y, self.w, h.min(self.h))
    }

    pub fn outset(&self, d: i32) -> Rect {
        self.inset(-d)
    }

    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn area(&self) -> i64 {
        if self.is_empty() { 0 } else { self.w as i64 * self.h as i64 }
    }

    pub fn split_top(&self, h: i32) -> (Rect, Rect) {
        let h = h.min(self.h);
        (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h, self.w, self.h - h))
    }

    pub fn split_left(&self, w: i32) -> (Rect, Rect) {
        let w = w.min(self.w);
        (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w, self.y, self.w - w, self.h))
    }

    pub fn centered(&self, w: i32, h: i32) -> Rect {
        Rect::new(self.x + (self.w - w) / 2, self.y + (self.h - h) / 2, w, h)
    }

    pub fn lerp(&self, to: &Rect, t: i32) -> Rect {
        let l = |a: i32, b: i32| a + (b - a) * t / 1024;
        Rect::new(l(self.x, to.x), l(self.y, to.y), l(self.w, to.w), l(self.h, to.h))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Radii {
    pub tl: i32,
    pub tr: i32,
    pub br: i32,
    pub bl: i32,
}

impl Radii {
    pub const fn all(r: i32) -> Self {
        Radii { tl: r, tr: r, br: r, bl: r }
    }

    pub const fn top(r: i32) -> Self {
        Radii { tl: r, tr: r, br: 0, bl: 0 }
    }

    pub const fn bottom(r: i32) -> Self {
        Radii { tl: 0, tr: 0, br: r, bl: r }
    }

    pub fn clamp(&self, rect: &Rect) -> Radii {
        let m = (rect.w.min(rect.h) / 2).max(0);
        Radii { tl: self.tl.clamp(0, m), tr: self.tr.clamp(0, m), br: self.br.clamp(0, m), bl: self.bl.clamp(0, m) }
    }

    pub fn shrink(&self, d: i32) -> Radii {
        Radii { tl: (self.tl - d).max(0), tr: (self.tr - d).max(0), br: (self.br - d).max(0), bl: (self.bl - d).max(0) }
    }

    pub fn max(&self) -> i32 {
        self.tl.max(self.tr).max(self.br).max(self.bl)
    }
}

impl From<i32> for Radii {
    fn from(r: i32) -> Self {
        Radii::all(r)
    }
}
