use ab_glyph::{Font as _, FontRef, GlyphId, ScaleFont, point};
use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::global::Global;
use crate::image::Mask;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Weight {
    #[default]
    Regular,
    Medium,
    Bold,
    Mono,
    MonoBold,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

pub struct Glyph {
    pub mask: Mask,
    pub left: i32,
    pub top: i32,
}

pub struct Fonts {
    faces: [FontRef<'static>; 5],
    glyphs: BTreeMap<(Weight, u16, u16), Glyph>,
}

static FONTS: Global<Fonts> = Global::new();

pub fn install(regular: &'static [u8], medium: &'static [u8], bold: &'static [u8]) -> bool {
    let (Ok(r), Ok(m), Ok(b)) = (FontRef::try_from_slice(regular), FontRef::try_from_slice(medium), FontRef::try_from_slice(bold)) else {
        return false;
    };
    let (mr, mb) = (r.clone(), b.clone());
    FONTS.set(Fonts { faces: [r, m, b, mr, mb], glyphs: BTreeMap::new() });
    true
}

pub fn install_mono(regular: &'static [u8], bold: &'static [u8]) -> bool {
    let (Ok(r), Ok(b)) = (FontRef::try_from_slice(regular), FontRef::try_from_slice(bold)) else {
        return false;
    };
    let Some(f) = FONTS.get() else { return false };
    f.faces[Weight::Mono as usize] = r;
    f.faces[Weight::MonoBold as usize] = b;
    f.glyphs.retain(|k, _| k.0 != Weight::Mono && k.0 != Weight::MonoBold);
    true
}

fn fonts() -> &'static mut Fonts {
    FONTS.get().expect("vise: fonts not installed")
}

impl Fonts {
    fn face(&self, w: Weight) -> &FontRef<'static> {
        &self.faces[w as usize]
    }

    fn glyph(&mut self, w: Weight, id: GlyphId, size: u16) -> &Glyph {
        let face = self.faces[w as usize].clone();
        self.glyphs.entry((w, id.0, size)).or_insert_with(|| {
            let g = id.with_scale_and_position(size as f32, point(0.0, 0.0));
            match face.outline_glyph(g) {
                Some(outline) => {
                    let b = outline.px_bounds();
                    let (gw, gh) = ((b.max.x - b.min.x) as i32, (b.max.y - b.min.y) as i32);
                    let mut mask = Mask::new(gw, gh);
                    outline.draw(|x, y, c| {
                        let i = (y as i32 * gw + x as i32) as usize;
                        if i < mask.data.len() {
                            mask.data[i] = (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        }
                    });
                    Glyph { mask, left: b.min.x as i32, top: b.min.y as i32 }
                }
                None => Glyph { mask: Mask::new(0, 0), left: 0, top: 0 },
            }
        })
    }
}

pub struct Metrics {
    pub ascent: i32,
    pub descent: i32,
    pub height: i32,
}

pub fn metrics(size: u16, weight: Weight) -> Metrics {
    let f = fonts().face(weight).as_scaled(size as f32);
    let ascent = libm::ceilf(f.ascent()) as i32;
    let descent = libm::floorf(f.descent()) as i32;
    Metrics { ascent, descent, height: ascent - descent }
}

pub fn layout(text: &str, size: u16, weight: Weight, mut f: impl FnMut(GlyphId, i32)) -> i32 {
    let face = fonts().face(weight).clone();
    let scaled = face.as_scaled(size as f32);
    let mut x = 0.0f32;
    let mut prev: Option<GlyphId> = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(p) = prev {
            x += scaled.kern(p, id);
        }
        f(id, libm::roundf(x) as i32);
        x += scaled.h_advance(id);
        prev = Some(id);
    }
    libm::ceilf(x) as i32
}

pub fn measure(text: &str, size: u16, weight: Weight) -> i32 {
    layout(text, size, weight, |_, _| {})
}

pub fn with_glyph<R>(weight: Weight, id: GlyphId, size: u16, f: impl FnOnce(&Glyph) -> R) -> R {
    f(fonts().glyph(weight, id, size))
}

pub fn ellipsize(text: &str, size: u16, weight: Weight, max_width: i32) -> String {
    if measure(text, size, weight) <= max_width {
        return String::from(text);
    }
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        out.push('…');
        if measure(&out, size, weight) > max_width {
            out.pop();
            out.pop();
            out.push('…');
            return out;
        }
        out.pop();
    }
    out
}
