use alloc::vec::Vec;

use vise::{Color, Image};

const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

fn dither(c: (i32, i32, i32), x: i32, y: i32) -> u32 {
    let d = BAYER[((y & 3) * 4 + (x & 3)) as usize] * 16 - 120;
    let ch = |v: i32| ((v * 256 + d) / 256 / 256).clamp(0, 255) as u32;
    0xFF00_0000 | ch(c.0) << 16 | ch(c.1) << 8 | ch(c.2)
}

fn lerp(a: Color, b: Color, t: i32) -> (i32, i32, i32) {
    let t = t.clamp(0, 65536) as i64;
    let mix = |x: u8, y: u8| ((x as i64 * (65536 - t) + y as i64 * t) / 256) as i32;
    (mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

pub fn solid(w: i32, h: i32, c: Color) -> Image {
    Image::new(w, h, c.0 | 0xFF00_0000)
}

pub fn linear(w: i32, h: i32, from: Color, to: Color, angle_deg: f32) -> Image {
    let a = angle_deg.to_radians();
    let (dx, dy) = (libm::sinf(a), -libm::cosf(a));
    let half = (libm::fabsf(dx) * w as f32 + libm::fabsf(dy) * h as f32) / 2.0;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut img = Image::new(w, h, 0);
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 - cx) * dx + (y as f32 - cy) * dy) / half.max(1.0);
            let t = ((d + 1.0) / 2.0 * 65536.0) as i32;
            img.pixels[(y * w + x) as usize] = dither(lerp(from, to, t), x, y);
        }
    }
    img
}

pub fn radial(w: i32, h: i32, inner: Color, outer: Color, cx: f32, cy: f32) -> Image {
    let (px, py) = (cx * w as f32, cy * h as f32);
    let reach = libm::sqrtf((w * w + h * h) as f32) * 0.6;
    let mut img = Image::new(w, h, 0);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 - px, y as f32 - py);
            let t = (libm::sqrtf(fx * fx + fy * fy) / reach).min(1.0);
            img.pixels[(y * w + x) as usize] = dither(lerp(inner, outer, (t * 65536.0) as i32), x, y);
        }
    }
    img
}

pub fn mesh(w: i32, h: i32, corners: [Color; 4]) -> Image {
    let [tl, tr, br, bl] = corners;
    let mut img = Image::new(w, h, 0);
    for y in 0..h {
        let ty = y * 65536 / (h - 1).max(1);
        for x in 0..w {
            let tx = x * 65536 / (w - 1).max(1);
            let top = lerp(tl, tr, tx);
            let bottom = lerp(bl, br, tx);
            let ty64 = ty as i64;
            let mix = |a: i32, b: i32| ((a as i64 * (65536 - ty64) + b as i64 * ty64) / 65536) as i32;
            let c = (mix(top.0, bottom.0), mix(top.1, bottom.1), mix(top.2, bottom.2));
            img.pixels[(y * w + x) as usize] = dither(c, x, y);
        }
    }
    img
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Night {
    pub sky_top: Color,
    pub sky_bottom: Color,
    pub glow_a: Color,
    pub glow_b: Color,
    pub far: Color,
    pub near: Color,
}

impl Default for Night {
    fn default() -> Self {
        Night {
            sky_top: Color::hex(0x07061A),
            sky_bottom: Color::hex(0x2B1B54),
            glow_a: Color::hex(0x35E0B0),
            glow_b: Color::hex(0x8B5CF6),
            far: Color::hex(0x1A1436),
            near: Color::hex(0x0B0918),
        }
    }
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn below(&mut self, n: u32) -> u32 {
        self.next() % n.max(1)
    }
}

fn add_light(dst: &mut u32, c: Color, a: u32) {
    let ch = |shift: u32| (((*dst >> shift) & 0xFF) + ((c.0 >> shift) & 0xFF) * a / 255).min(255) << shift;
    *dst = 0xFF00_0000 | ch(16) | ch(8) | ch(0);
}

fn ridge(w: i32, base: f32, seed: f32, waves: &[(f32, f32)]) -> Vec<i32> {
    (0..w).map(|x| (base + waves.iter().map(|&(amp, freq)| amp * libm::sinf(x as f32 * freq + seed * freq * 977.0)).sum::<f32>()) as i32).collect()
}

pub fn night(w: i32, h: i32, p: &Night, seed: u32) -> Image {
    let mut img = linear(w, h, p.sky_top, p.sky_bottom, 180.0);
    let mut rng = Rng(seed.max(1) * 2_654_435_761 | 1);
    for _ in 0..(w * h / 2600) {
        let (x, y) = (rng.below(w as u32) as i32, rng.below((h * 3 / 4) as u32) as i32);
        let a = 60 + rng.below(195);
        add_light(&mut img.pixels[(y * w + x) as usize], Color::WHITE, a);
    }
    let phase = (seed % 1000) as f32 / 160.0;
    for (i, color) in [p.glow_a, p.glow_b].into_iter().enumerate() {
        let base = h as f32 * (0.26 + 0.1 * i as f32);
        let freq = 0.0035 + 0.0012 * i as f32;
        for x in 0..w {
            let fx = x as f32;
            let cy = base + 60.0 * libm::sinf(fx * freq + phase + i as f32 * 2.0) + 20.0 * libm::sinf(fx * freq * 2.7 + phase);
            let thick = 40.0 + 25.0 * libm::sinf(fx * freq * 1.6 + phase * 0.7);
            let edge = 1.0 - libm::fabsf(fx / w as f32 * 2.0 - 1.0) * 0.7;
            let top = (cy - thick * 3.0).max(0.0) as i32;
            let bottom = ((cy + thick) as i32).min(h);
            for y in top..bottom {
                let d = y as f32 - cy;
                let fall = if d < 0.0 { 1.0 + d / (thick * 3.0) } else { 1.0 - d / thick };
                let a = (fall.max(0.0) * fall.max(0.0) * 150.0 * edge) as u32;
                if a > 0 {
                    add_light(&mut img.pixels[(y * w + x) as usize], color, a);
                }
            }
        }
    }
    let s = (seed % 97) as f32;
    let layers = [
        (ridge(w, h as f32 * 0.74, s, &[(38.0, 0.004), (16.0, 0.013), (5.0, 0.041)]), p.far),
        (ridge(w, h as f32 * 0.84, s + 3.0, &[(30.0, 0.006), (12.0, 0.019), (4.0, 0.057)]), p.near),
    ];
    for (line, color) in layers.iter() {
        for (x, &top) in line.iter().enumerate() {
            for y in top.max(0)..h {
                img.pixels[(y * w + x as i32) as usize] = color.0 | 0xFF00_0000;
            }
        }
    }
    img
}
