/// sRGB color with straight (not premultiplied) alpha, the layout vise draws with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color32(pub [u8; 4]);

impl Color32 {
    pub const TRANSPARENT: Color32 = Color32::from_rgba_unmultiplied(0, 0, 0, 0);
    pub const BLACK: Color32 = Color32::from_rgb(0, 0, 0);
    pub const DARK_GRAY: Color32 = Color32::from_rgb(96, 96, 96);
    pub const GRAY: Color32 = Color32::from_rgb(160, 160, 160);
    pub const LIGHT_GRAY: Color32 = Color32::from_rgb(220, 220, 220);
    pub const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
    pub const BROWN: Color32 = Color32::from_rgb(165, 42, 42);
    pub const DARK_RED: Color32 = Color32::from_rgb(0x8B, 0, 0);
    pub const RED: Color32 = Color32::from_rgb(255, 0, 0);
    pub const LIGHT_RED: Color32 = Color32::from_rgb(255, 128, 128);
    pub const ORANGE: Color32 = Color32::from_rgb(255, 165, 0);
    pub const YELLOW: Color32 = Color32::from_rgb(255, 255, 0);
    pub const LIGHT_YELLOW: Color32 = Color32::from_rgb(255, 255, 0xE0);
    pub const KHAKI: Color32 = Color32::from_rgb(240, 230, 140);
    pub const DARK_GREEN: Color32 = Color32::from_rgb(0, 0x64, 0);
    pub const GREEN: Color32 = Color32::from_rgb(0, 255, 0);
    pub const LIGHT_GREEN: Color32 = Color32::from_rgb(0x90, 0xEE, 0x90);
    pub const DARK_BLUE: Color32 = Color32::from_rgb(0, 0, 0x8B);
    pub const BLUE: Color32 = Color32::from_rgb(0, 0, 255);
    pub const LIGHT_BLUE: Color32 = Color32::from_rgb(0xAD, 0xD8, 0xE6);
    pub const GOLD: Color32 = Color32::from_rgb(255, 215, 0);
    pub const PLACEHOLDER: Color32 = Color32::from_rgba_unmultiplied(64, 254, 0, 128);

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Color32 {
        Color32([r, g, b, 255])
    }

    pub const fn from_rgba_unmultiplied(r: u8, g: u8, b: u8, a: u8) -> Color32 {
        Color32([r, g, b, a])
    }

    pub fn from_rgba_premultiplied(r: u8, g: u8, b: u8, a: u8) -> Color32 {
        if a == 0 {
            return Color32::TRANSPARENT;
        }
        let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
        Color32([un(r), un(g), un(b), a])
    }

    pub const fn from_gray(l: u8) -> Color32 {
        Color32::from_rgb(l, l, l)
    }

    pub const fn from_black_alpha(a: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(0, 0, 0, a)
    }

    pub const fn from_white_alpha(a: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(255, 255, 255, a)
    }

    /// `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn from_hex(hex: &str) -> Result<Color32, ()> {
        let h = hex.strip_prefix('#').unwrap_or(hex);
        let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2).ok_or(())?, 16).map_err(|_| ());
        match h.len() {
            3 => {
                let n = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).map(|v| v * 17).map_err(|_| ());
                Ok(Color32::from_rgb(n(0)?, n(1)?, n(2)?))
            }
            6 => Ok(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?)),
            8 => Ok(Color32::from_rgba_unmultiplied(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => Err(()),
        }
    }

    pub const fn r(&self) -> u8 {
        self.0[0]
    }

    pub const fn g(&self) -> u8 {
        self.0[1]
    }

    pub const fn b(&self) -> u8 {
        self.0[2]
    }

    pub const fn a(&self) -> u8 {
        self.0[3]
    }

    pub const fn to_array(&self) -> [u8; 4] {
        self.0
    }

    pub fn is_opaque(&self) -> bool {
        self.a() == 255
    }

    pub fn to_opaque(self) -> Color32 {
        Color32([self.r(), self.g(), self.b(), 255])
    }

    pub fn gamma_multiply(self, factor: f32) -> Color32 {
        let a = (self.a() as f32 * factor.clamp(0.0, 1.0) + 0.5) as u8;
        Color32([self.r(), self.g(), self.b(), a])
    }

    pub fn linear_multiply(self, factor: f32) -> Color32 {
        self.gamma_multiply(factor)
    }

    pub fn lerp_to_gamma(self, other: Color32, t: f32) -> Color32 {
        Color32::from(vise::Color::from(self).mix(other.into(), (t.clamp(0.0, 1.0) * 255.0) as u8))
    }

    pub fn with_alpha(self, a: u8) -> Color32 {
        Color32([self.r(), self.g(), self.b(), a])
    }
}

impl From<vise::Color> for Color32 {
    fn from(c: vise::Color) -> Color32 {
        Color32([c.r(), c.g(), c.b(), c.a()])
    }
}

impl From<Color32> for vise::Color {
    fn from(c: Color32) -> vise::Color {
        vise::Color::rgba(c.r(), c.g(), c.b(), c.a())
    }
}

/// Hue, saturation, value and alpha in 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsva {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: f32,
}

impl Hsva {
    pub fn new(h: f32, s: f32, v: f32, a: f32) -> Hsva {
        Hsva { h, s, v, a }
    }

    pub fn to_srgba_unmultiplied(&self) -> [u8; 4] {
        let h = (self.h - self.h.floor()) * 6.0;
        let (s, v) = (self.s.clamp(0.0, 1.0), self.v.clamp(0.0, 1.0));
        let i = h.floor();
        let f = h - i;
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        let (r, g, b) = match i as i32 % 6 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        let c = |x: f32| (x * 255.0 + 0.5) as u8;
        [c(r), c(g), c(b), c(self.a.clamp(0.0, 1.0))]
    }
}

impl From<Hsva> for Color32 {
    fn from(h: Hsva) -> Color32 {
        Color32(h.to_srgba_unmultiplied())
    }
}

impl From<Color32> for Hsva {
    fn from(c: Color32) -> Hsva {
        let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            {
                let x = (g - b) / d;
                (x - 6.0 * (x / 6.0).floor()) / 6.0
            }
        } else if max == g {
            ((b - r) / d + 2.0) / 6.0
        } else {
            ((r - g) / d + 4.0) / 6.0
        };
        Hsva { h, s: if max == 0.0 { 0.0 } else { d / max }, v: max, a: c.a() as f32 / 255.0 }
    }
}
