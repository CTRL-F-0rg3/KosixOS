#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord, Hash)]
pub struct Color(pub u32);

impl Color {
    pub const TRANSPARENT: Color = Color(0);
    pub const BLACK: Color = Color(0xFF00_0000);
    pub const WHITE: Color = Color(0xFFFF_FFFF);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color((a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
    }

    pub const fn hex(rgb: u32) -> Self {
        Color(0xFF00_0000 | (rgb & 0x00FF_FFFF))
    }

    pub const fn a(self) -> u8 {
        (self.0 >> 24) as u8
    }

    pub const fn r(self) -> u8 {
        (self.0 >> 16) as u8
    }

    pub const fn g(self) -> u8 {
        (self.0 >> 8) as u8
    }

    pub const fn b(self) -> u8 {
        self.0 as u8
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Color((self.0 & 0x00FF_FFFF) | (a as u32) << 24)
    }

    pub const fn fade(self, a: u8) -> Self {
        self.with_alpha(((self.a() as u32 * a as u32 + 127) / 255) as u8)
    }

    pub fn mix(self, other: Color, t: u8) -> Color {
        let lerp = |a: u8, b: u8| ((a as u32 * (255 - t as u32) + b as u32 * t as u32 + 127) / 255) as u8;
        Color::rgba(
            lerp(self.r(), other.r()),
            lerp(self.g(), other.g()),
            lerp(self.b(), other.b()),
            lerp(self.a(), other.a()),
        )
    }

    pub fn lighten(self, t: u8) -> Color {
        self.mix(Color::WHITE.with_alpha(self.a()), t)
    }

    pub fn darken(self, t: u8) -> Color {
        self.mix(Color::BLACK.with_alpha(self.a()), t)
    }

    pub fn luma(self) -> u8 {
        ((self.r() as u32 * 54 + self.g() as u32 * 183 + self.b() as u32 * 19) >> 8) as u8
    }
}

pub const fn pct(v: u32) -> u8 {
    if v >= 100 { 255 } else { ((v * 255 + 50) / 100) as u8 }
}

#[inline(always)]
pub fn blend(dst: u32, src: u32, alpha: u32) -> u32 {
    let a = alpha + (alpha >> 7);
    let ia = 256 - a;
    let rb = (((src & 0x00FF_00FF) * a + (dst & 0x00FF_00FF) * ia) >> 8) & 0x00FF_00FF;
    let g = (((src & 0x0000_FF00) * a + (dst & 0x0000_FF00) * ia) >> 8) & 0x0000_FF00;
    0xFF00_0000 | rb | g
}

#[inline(always)]
pub fn over(dst: u32, src: u32, alpha: u32) -> u32 {
    let da = dst >> 24;
    if da == 0 {
        return (src & 0x00FF_FFFF) | alpha << 24;
    }
    if da == 255 {
        return blend(dst, src, alpha);
    }
    let keep = da * (255 - alpha) / 255;
    let out = alpha + keep;
    let ch = |s: u32| ((((src >> s) & 0xFF) * alpha + ((dst >> s) & 0xFF) * keep) / out) << s;
    out << 24 | ch(16) | ch(8) | ch(0)
}

#[inline(always)]
pub fn mul_alpha(a: u32, b: u32) -> u32 {
    (a * b + 127) / 255
}
