use alloc::vec::Vec;

use libm::{expf, floorf, powf, sinf, sqrtf};
use vise::Image;

const BAYER: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
const STAR_COLORS: [[f32; 3]; 4] = [[219.0, 234.0, 254.0], [248.0, 250.0, 252.0], [254.0, 243.0, 199.0], [199.0, 210.0, 254.0]];
const DUST: [(f32, f32, f32, [f32; 3], f32); 3] = [
    (0.34, 0.545, 0.36, [96.0, 165.0, 250.0], 0.07),
    (0.62, 0.40, 0.38, [167.0, 139.0, 250.0], 0.06),
    (0.48, 0.495, 0.28, [253.0, 230.0, 138.0], 0.045),
];
const SHADE: [f32; 3] = [3.0, 5.0, 12.0];

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27D4_EB2D) ^ (y as u32).wrapping_mul(0x1656_67B1) ^ seed.wrapping_mul(0x9E37_79B9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (fx0, fy0) = (floorf(x), floorf(y));
    let (fx, fy) = (x - fx0, y - fy0);
    let (ix, iy) = (fx0 as i32, fy0 as i32);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash(ix, iy, seed);
    let b = hash(ix + 1, iy, seed);
    let c = hash(ix, iy + 1, seed);
    let d = hash(ix + 1, iy + 1, seed);
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

fn fbm(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let (mut value, mut amp, mut freq) = (0.0, 0.5, 1.0);
    for _ in 0..octaves {
        value += amp * noise(x * freq, y * freq, seed);
        freq *= 2.03;
        amp *= 0.5;
    }
    value
}

fn texel(nx: f32, ny: f32, seed: u32) -> [f32; 3] {
    let diag = nx * 0.78 + ny * 0.62 - 0.72;
    let band = expf(-(diag * diag) * 10.5);
    let wx = fbm(nx * 3.2 + 1.4, ny * 3.2 + 2.1, 4, seed);
    let wy = fbm(nx * 3.2 + 5.2, ny * 3.2 + 1.3, 4, seed);
    let main = fbm(nx * 4.5 + wx * 1.45, ny * 4.5 + wy * 1.45, 5, seed);
    let detail = fbm(nx * 9.0 - wy * 1.1, ny * 9.0 + wx * 1.1, 4, seed);
    let lane_raw = fbm(nx * 5.2 + wx * 1.8 + 3.1, ny * 5.2 + wy * 1.8 - 1.7, 4, seed);
    let lane = (1.0 - powf(((lane_raw - 0.46).max(0.0)) * 2.6, 1.6)).max(0.0);
    let density = ((main * 0.72 + detail * 0.28) - 0.34).max(0.0) * band * 1.9;
    let glow = powf(density.min(1.0), 1.35) * lane;
    let core = powf((glow - 0.38).max(0.0) / 0.62, 1.8);
    let tint = noise(nx * 3.5 + 2.0, ny * 3.5 + 4.0, seed);
    let r = 6.0 + nx * 5.0 + glow * 34.0 + glow * tint * 36.0 + core * 52.0;
    let g = 10.0 + (1.0 - ny) * 7.0 + glow * 54.0 + core * 44.0;
    let b = 22.0 + nx * 10.0 + glow * 105.0 + glow * (1.0 - tint) * 24.0 + core * 36.0;
    [r.min(255.0), g.min(255.0), b.min(255.0)]
}

struct Texture {
    w: i32,
    h: i32,
    data: Vec<[f32; 3]>,
}

impl Texture {
    fn build(w: i32, h: i32, seed: u32) -> Texture {
        let tw = ((w as f32 * 0.28) as i32).max(240);
        let th = ((h as f32 * 0.28) as i32).max(160);
        let mut data = Vec::with_capacity((tw * th) as usize);
        for y in 0..th {
            for x in 0..tw {
                data.push(texel(x as f32 / tw as f32, y as f32 / th as f32, seed));
            }
        }
        Texture { w: tw, h: th, data }
    }

    fn at(&self, x: i32, y: i32) -> [f32; 3] {
        self.data[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize]
    }

    fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let (x0, y0) = (floorf(u), floorf(v));
        let (fx, fy) = (u - x0, v - y0);
        let (ix, iy) = (x0 as i32, y0 as i32);
        let (a, b, c, d) = (self.at(ix, iy), self.at(ix + 1, iy), self.at(ix, iy + 1), self.at(ix + 1, iy + 1));
        core::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            top + (bottom - top) * fy
        })
    }
}

struct Rng(u32);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }
}

fn pack(c: [f32; 3], x: i32, y: i32) -> u32 {
    let d = (BAYER[((y & 3) * 4 + (x & 3)) as usize] - 7.5) / 16.0;
    let ch = |v: f32| ((v + d + 0.5).clamp(0.0, 255.0)) as u32;
    0xFF00_0000 | ch(c[0]) << 16 | ch(c[1]) << 8 | ch(c[2])
}

fn unpack(p: u32) -> [f32; 3] {
    [((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32]
}

fn over(dst: &mut u32, c: [f32; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let a = a.min(1.0);
    let d = unpack(*dst);
    let ch = |i: usize| (d[i] + (c[i] - d[i]) * a + 0.5) as u32;
    *dst = 0xFF00_0000 | ch(0) << 16 | ch(1) << 8 | ch(2);
}

fn star(img: &mut Image, sx: f32, sy: f32, size: f32, alpha: f32, color: [f32; 3], halo: bool) {
    let reach = if halo { size * 5.5 } else { size + 1.0 };
    let (w, h) = (img.width, img.height);
    let (x0, x1) = ((sx - reach).max(0.0) as i32, ((sx + reach) as i32 + 1).min(w - 1));
    let (y0, y1) = ((sy - reach).max(0.0) as i32, ((sy + reach) as i32 + 1).min(h - 1));
    let area = (size * 2.0).min(1.0);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - sx, y as f32 + 0.5 - sy);
            let d = sqrtf(dx * dx + dy * dy);
            let px = &mut img.pixels[(y * w + x) as usize];
            if halo && d < reach {
                over(px, color, alpha * 0.38 * (1.0 - d / reach));
            }
            let cov = (size + 0.5 - d).clamp(0.0, 1.0) * area;
            over(px, color, alpha * cov);
        }
    }
}

pub fn nebula(w: i32, h: i32, seed: u32) -> Image {
    let seed = seed.max(1);
    let tex = Texture::build(w, h, seed);
    let reach = w.max(h) as f32;
    let (sx, sy) = (tex.w as f32 / w as f32, tex.h as f32 / h as f32);
    let mut img = Image::new(w, h, 0);
    for y in 0..h {
        for x in 0..w {
            let mut c = tex.sample((x as f32 + 0.5) * sx - 0.5, (y as f32 + 0.5) * sy - 0.5);
            for (cx, cy, r, color, a) in DUST {
                let (dx, dy) = (x as f32 - cx * w as f32, y as f32 - cy * h as f32);
                let rad = reach * r;
                let t = ((sqrtf(dx * dx + dy * dy) - rad * 0.05) / (rad * 0.95)).clamp(0.0, 1.0);
                let k = a * (1.0 - t);
                for i in 0..3 {
                    c[i] += color[i] * k * (255.0 - c[i]) / 255.0;
                }
            }
            img.pixels[(y * w + x) as usize] = pack(c, x, y);
        }
    }
    let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
    for _ in 0..(w * h / 7500) {
        let (x, y) = (rng.unit(), rng.unit());
        let diag = x * 0.78 + y * 0.62 - 0.72;
        let near = expf(-(diag * diag) * 9.0);
        let bright = rng.unit() < 0.06 + near * 0.08;
        let color = STAR_COLORS[((rng.unit() * 4.0) as usize).min(3)];
        let size = if bright { rng.unit() * 1.3 + 1.1 } else { rng.unit() * 0.9 + 0.35 };
        let base = if bright { 0.55 + rng.unit() * 0.35 } else { 0.14 + rng.unit() * 0.32 };
        let halo = bright && rng.unit() < 0.45;
        let alpha = (base + sinf(rng.unit() * core::f32::consts::TAU) * 0.14).clamp(0.04, 0.95);
        star(&mut img, x * w as f32, y * h as f32, size, alpha, color, halo);
    }
    let corner = sqrtf(0.52 * 0.52 * 2.0);
    for y in 0..h {
        let fy = y as f32 / h as f32 - 0.48;
        for x in 0..w {
            let fx = x as f32 / w as f32 - 0.52;
            let t = ((sqrtf(fx * fx + fy * fy) / corner - 0.45) / 0.55).clamp(0.0, 1.0);
            over(&mut img.pixels[(y * w + x) as usize], SHADE, 0.65 * t);
        }
    }
    img
}
