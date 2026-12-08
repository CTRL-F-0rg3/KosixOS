use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use vise::global::Global;
use vise::{Canvas, Color, Image, Mask, Path};

pub enum Fill {
    Solid(u32),
    Radial { cx: f32, cy: f32, rx: f32, ry: f32, stops: &'static [(f32, u32)] },
}

pub struct Layer {
    fill: Fill,
    rotate: Option<(f32, f32, f32)>,
    subpaths: &'static [&'static [f32]],
}

pub struct Logo {
    width: f32,
    height: f32,
    layers: &'static [Layer],
}

mod data {
    use super::{Fill, Layer, Logo};
    include!(concat!(env!("OUT_DIR"), "/logo.rs"));
}

const DETAILED_FROM: i32 = 72;

enum Raster {
    Mask(Color, Mask),
    Image(Image),
}

static CACHE: Global<BTreeMap<i32, Vec<Raster>>> = Global::new();

fn logo_for(width: i32) -> &'static Logo {
    if width >= DETAILED_FROM { &data::SHADED } else { &data::FLAT }
}

fn rotate(p: (f32, f32), r: Option<(f32, f32, f32)>) -> (f32, f32) {
    match r {
        Some((a, cx, cy)) => {
            let (s, c) = (libm::sinf(a), libm::cosf(a));
            let (dx, dy) = (p.0 - cx, p.1 - cy);
            (cx + dx * c - dy * s, cy + dx * s + dy * c)
        }
        None => p,
    }
}

fn path(ops: &[f32], r: Option<(f32, f32, f32)>) -> Path {
    let mut p = Path::new();
    let mut i = 0;
    let pt = |k: usize| rotate((ops[k], ops[k + 1]), r);
    while i < ops.len() {
        match ops[i] as u8 {
            0 => {
                let (x, y) = pt(i + 1);
                p = p.move_to(x, y);
                i += 3;
            }
            1 => {
                let (x, y) = pt(i + 1);
                p = p.line_to(x, y);
                i += 3;
            }
            2 => {
                let ((a, b), (c, d), (e, f)) = (pt(i + 1), pt(i + 3), pt(i + 5));
                p = p.cubic_to(a, b, c, d, e, f);
                i += 7;
            }
            _ => {
                p = p.close();
                i += 1;
            }
        }
    }
    p
}

fn even_odd(layer: &Layer, w: i32, h: i32, scale: f32) -> Mask {
    let mut mask = Mask::new(w, h);
    for sub in layer.subpaths {
        let m = path(sub, layer.rotate).rasterize(w, h, scale);
        for (d, &s) in mask.data.iter_mut().zip(m.data.iter()) {
            let (a, b) = (*d as u32, s as u32);
            *d = (a + b - 2 * a * b / 255) as u8;
        }
    }
    mask
}

fn gradient(stops: &[(f32, u32)], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let mut prev = stops[0];
    for &s in stops {
        if t <= s.0 {
            let span = (s.0 - prev.0).max(0.0001);
            let k = (((t - prev.0) / span).clamp(0.0, 1.0) * 255.0) as u8;
            return Color::hex(prev.1).mix(Color::hex(s.1), k);
        }
        prev = s;
    }
    Color::hex(prev.1)
}

fn build(width: i32) -> Vec<Raster> {
    let logo = logo_for(width);
    let scale = width as f32 / logo.width;
    let h = height_for(width) + 1;
    let w = width + 1;
    logo.layers
        .iter()
        .map(|layer| {
            let mask = even_odd(layer, w, h, scale);
            match layer.fill {
                Fill::Solid(rgb) => Raster::Mask(Color::hex(rgb), mask),
                Fill::Radial { cx, cy, rx, ry, stops } => {
                    let back = layer.rotate.map(|(a, px, py)| (-a, px, py));
                    let mut img = Image::new(w, h, 0);
                    for y in 0..h {
                        for x in 0..w {
                            let m = mask.at(x, y);
                            if m == 0 {
                                continue;
                            }
                            let (lx, ly) = rotate(((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale), back);
                            let t = libm::sqrtf(((lx - cx) / rx) * ((lx - cx) / rx) + ((ly - cy) / ry) * ((ly - cy) / ry));
                            img.pixels[(y * w + x) as usize] = gradient(stops, t).with_alpha(m).0;
                        }
                    }
                    Raster::Image(img)
                }
            }
        })
        .collect()
}

pub fn height_for(width: i32) -> i32 {
    let logo = logo_for(width);
    (width as f32 * logo.height / logo.width) as i32
}

pub fn draw(c: &mut Canvas, x: i32, y: i32, width: i32, tint: Option<Color>) {
    let layers = CACHE.get_or_init(BTreeMap::new).entry(width).or_insert_with(|| build(width));
    for layer in layers.iter() {
        match layer {
            Raster::Mask(color, mask) => {
                let col = match tint {
                    Some(t) if color.luma() > 40 => color.mix(t, 140),
                    _ => *color,
                };
                c.draw_mask(mask, x, y, col);
            }
            Raster::Image(img) => c.blit(img, x, y),
        }
    }
}
