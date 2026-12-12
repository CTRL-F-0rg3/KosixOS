use vise::Rect;

pub struct Column {
    area: Rect,
    y: i32,
    gap: i32,
}

impl Column {
    pub fn new(area: Rect, gap: i32) -> Column {
        Column { area, y: area.y, gap }
    }

    pub fn next(&mut self, h: i32) -> Rect {
        let r = Rect::new(self.area.x, self.y, self.area.w, h);
        self.y += h + self.gap;
        r
    }

    pub fn skip(&mut self, h: i32) {
        self.y += h;
    }

    pub fn rest(&self) -> Rect {
        Rect::new(self.area.x, self.y, self.area.w, (self.area.bottom() - self.y).max(0))
    }
}

pub struct Row {
    area: Rect,
    x: i32,
    gap: i32,
}

impl Row {
    pub fn new(area: Rect, gap: i32) -> Row {
        Row { area, x: area.x, gap }
    }

    pub fn next(&mut self, w: i32) -> Rect {
        let r = Rect::new(self.x, self.area.y, w, self.area.h);
        self.x += w + self.gap;
        r
    }

    pub fn from_right(&mut self, w: i32) -> Rect {
        let right = self.area.right();
        self.area.w -= w + self.gap;
        Rect::new(right - w, self.area.y, w, self.area.h)
    }

    pub fn rest(&self) -> Rect {
        Rect::new(self.x, self.area.y, (self.area.right() - self.x).max(0), self.area.h)
    }
}

pub fn split_columns(area: Rect, n: usize, gap: i32) -> impl Iterator<Item = Rect> {
    let n = n.max(1) as i32;
    let w = (area.w - gap * (n - 1)) / n;
    (0..n).map(move |i| Rect::new(area.x + i * (w + gap), area.y, w, area.h))
}
