use vise::{Canvas, Color, Paint, Radii, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fill {
    #[default]
    None,
    Solid(Color),
    Vertical(Color, Color),
    Horizontal(Color, Color),
    Glass(Color),
    Gradient(Paint),
    Frosted(Paint),
}

impl Fill {
    pub fn paint(self) -> Option<Paint> {
        match self {
            Fill::None => None,
            Fill::Solid(c) => Some(Paint::Solid(c)),
            Fill::Vertical(a, b) => Some(Paint::Vertical(a, b)),
            Fill::Horizontal(a, b) => Some(Paint::Horizontal(a, b)),
            Fill::Glass(c) => Some(Paint::Glass(c)),
            Fill::Gradient(p) | Fill::Frosted(p) => Some(p),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shadow {
    pub dx: i32,
    pub dy: i32,
    pub blur: i32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BoxStyle {
    pub fill: Fill,
    pub radius: Radii,
    pub border: i32,
    pub border_color: Color,
    pub shadow: Option<Shadow>,
}

impl BoxStyle {
    pub fn draw(&self, c: &mut Canvas, rect: Rect) {
        if rect.w <= 0 || rect.h <= 0 {
            return;
        }
        let radius = self.radius.clamp(&rect);
        if let Some(s) = self.shadow {
            c.shadow(rect, radius.max(), s.blur, s.color, s.dx, s.dy);
        }
        if let Fill::Frosted(_) = self.fill {
            c.fill_rounded(rect, radius, Paint::Glass(Color::TRANSPARENT));
        }
        if let Some(paint) = self.fill.paint() {
            c.fill_rounded(rect, radius, paint);
        }
        if self.border > 0 && self.border_color.a() > 0 {
            c.stroke_rounded(rect, radius, self.border, self.border_color);
        }
    }

    pub fn is_visible(&self) -> bool {
        self.fill != Fill::None || self.shadow.is_some() || (self.border > 0 && self.border_color.a() > 0)
    }
}
