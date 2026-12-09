use alloc::vec::Vec;

use vise::color::blend;
use vise::{Color, Image};

use crate::theme::Palette;

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

fn add(dst: u32, c: Color, amount: u32) -> u32 {
    let ch = |shift: u32| -> u32 {
        let d = (dst >> shift) & 0xFF;
        let s = ((c.0 >> shift) & 0xFF) * amount / 255;
        (d + s).min(255) << shift
    };
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

fn sky(p: &Palette, t: i32) -> Color {
    if t < 512 {
        p.sky_top.mix(p.sky_mid, (t * 255 / 512) as u8)
    } else {
        p.sky_mid.mix(p.sky_bottom, ((t - 512) * 255 / 512) as u8)
    }
}

fn ridge(w: i32, base: f32, amps: &[(f32, f32, f32)]) -> Vec<i32> {
    (0..w)
        .map(|x| {
            let fx = x as f32;
            let h: f32 = amps.iter().map(|&(a, f, ph)| a * libm::sinf(fx * f + ph)).sum();
            (base + h) as i32
        })
        .collect()
}

pub fn generate(p: &Palette, w: i32, h: i32, stars: u32) -> Image {
    let mut img = Image::new(w, h, 0);
    let horizon = h * 70 / 100;

    for y in 0..h {
        let t = (y * 1024 / horizon.max(1)).min(1023);
        let c = sky(p, t).0 | 0xFF00_0000;
        img.pixels[(y * w) as usize..((y + 1) * w) as usize].fill(c);
    }

    let ribbons: [(f32, f32, f32, f32, Color, i32); 3] = [
        (0.22, 0.0042, 0.6, 70.0, p.aurora_a, 120),
        (0.30, 0.0031, 2.1, 55.0, p.aurora_b, 80),
        (0.17, 0.0057, 4.0, 40.0, p.aurora_a.mix(p.aurora_b, 128), 60),
    ];
    for &(base, freq, phase, amp, color, strength) in ribbons.iter() {
        let centers: Vec<(i32, i32)> = (0..w)
            .map(|x| {
                let fx = x as f32;
                let cy = h as f32 * base + amp * libm::sinf(fx * freq + phase) + 18.0 * libm::sinf(fx * freq * 3.1 + phase * 1.7);
                let thick = 46.0 + 30.0 * libm::sinf(fx * freq * 1.9 + phase * 0.5);
                (cy as i32, thick.max(12.0) as i32)
            })
            .collect();
        for (x, &(cy, thick)) in centers.iter().enumerate() {
            let fade = (((x as i32 * 1024 / w) - 512).abs() * 255 / 512) as u32;
            let edge = 255 - fade * 3 / 4;
            for y in (cy - thick * 3).max(0)..(cy + thick).min(horizon) {
                let d = y - cy;
                let falloff = if d < 0 { (thick * 3 + d) * 255 / (thick * 3) } else { (thick - d) * 255 / thick };
                let a = (falloff.max(0) as u32 * falloff.max(0) as u32 / 255) * strength as u32 / 255 * edge / 255;
                if a > 0 {
                    let i = (y * w + x as i32) as usize;
                    img.pixels[i] = add(img.pixels[i], color, a);
                }
            }
        }
    }

    if p.dark {
        for i in 0..stars {
            let r = hash(i.wrapping_mul(2654435761).wrapping_add(17));
            let x = (r % w as u32) as i32;
            let y = (hash(r) % (horizon as u32 * 3 / 4)) as i32;
            let b = 90 + hash(r ^ 0xABCD) % 166;
            let idx = (y * w + x) as usize;
            img.pixels[idx] = add(img.pixels[idx], Color::WHITE, b);
            if b > 225 && x + 1 < w && y + 1 < h {
                for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let j = ((y + dy) * w + (x + dx).max(0)) as usize;
                    img.pixels[j] = add(img.pixels[j], Color::WHITE, b / 3);
                }
            }
        }
    }

    let (mx, my, mr) = (w * 78 / 100, h * 17 / 100, h * 45 / 1000);
    let glow = mr * 5;
    for y in (my - glow).max(0)..(my + glow).min(h) {
        for x in (mx - glow).max(0)..(mx + glow).min(w) {
            let d2 = (x - mx) * (x - mx) + (y - my) * (y - my);
            let i = (y * w + x) as usize;
            if d2 <= mr * mr {
                let edge = (mr * mr - d2).min(mr * 2) * 255 / (mr * 2);
                img.pixels[i] = blend(img.pixels[i], p.moon.0, edge as u32);
            } else {
                let d = libm::sqrtf(d2 as f32) as i32;
                let a = ((glow - d).max(0) * 255 / glow) as u32;
                img.pixels[i] = add(img.pixels[i], p.moon, a * a / 255 / if p.dark { 3 } else { 2 });
            }
        }
    }

    let far = ridge(w, horizon as f32 - h as f32 * 0.09, &[(38.0, 0.006, 0.4), (16.0, 0.017, 1.3), (6.0, 0.05, 2.0)]);
    let near = ridge(w, horizon as f32 - h as f32 * 0.02, &[(30.0, 0.0045, 2.6), (12.0, 0.021, 0.2), (5.0, 0.07, 1.1)]);
    for x in 0..w {
        let (fy, ny) = (far[x as usize], near[x as usize]);
        for y in fy.max(0)..horizon {
            let i = (y * w + x) as usize;
            let mist = ((y - fy) * 180 / (horizon - fy).max(1)) as u32;
            img.pixels[i] = blend(p.hills_far.0, sky(p, 1023).0, mist / 3);
        }
        for y in ny.max(0)..horizon {
            let i = (y * w + x) as usize;
            img.pixels[i] = p.hills_near.0 | 0xFF00_0000;
        }
    }

    for y in horizon..h {
        let mirror = (horizon - 1 - (y - horizon) * 2).max(0);
        let depth = ((y - horizon) * 255 / (h - horizon).max(1)) as u32;
        for x in 0..w {
            let wave = (hash((y as u32) << 16 ^ (x as u32 / 24)) % 9) as i32 - 4;
            let sx = (x + wave * (1 + depth as i32 / 96)).clamp(0, w - 1);
            let src = img.pixels[(mirror * w + sx) as usize];
            let water = blend(src, p.water.0, 110 + depth * 120 / 255);
            img.pixels[(y * w + x) as usize] = water;
        }
    }
    let lx = mx;
    for y in horizon + 2..h {
        let spread = 6 + (y - horizon) / 3;
        let band = (hash(y as u32 * 31) % 3) as i32;
        if band == 0 {
            continue;
        }
        for x in (lx - spread).max(0)..(lx + spread).min(w) {
            let a = ((spread - (x - lx).abs()) * 90 / spread) as u32;
            let i = (y * w + x) as usize;
            img.pixels[i] = add(img.pixels[i], p.moon, a);
        }
    }
    img
}
