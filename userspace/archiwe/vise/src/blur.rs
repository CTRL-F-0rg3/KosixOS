use alloc::vec;
use alloc::vec::Vec;

use crate::image::{Image, Mask};

fn box_pass(src: &[u32], dst: &mut [u32], len: usize, count: usize, step: usize, line: usize, r: usize) {
    let div = (2 * r + 1) as u32;
    for l in 0..count {
        let base = l * line;
        let at = |i: usize| src[base + i.min(len - 1) * step];
        let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
        for i in 0..=2 * r {
            let p = at(i.saturating_sub(r));
            sr += (p >> 16) & 0xFF;
            sg += (p >> 8) & 0xFF;
            sb += p & 0xFF;
        }
        for i in 0..len {
            dst[base + i * step] = 0xFF00_0000 | ((sr / div) << 16) | ((sg / div) << 8) | (sb / div);
            let add = at(i + r + 1);
            let sub = at(i.saturating_sub(r));
            sr = sr + ((add >> 16) & 0xFF) - ((sub >> 16) & 0xFF);
            sg = sg + ((add >> 8) & 0xFF) - ((sub >> 8) & 0xFF);
            sb = sb + (add & 0xFF) - (sub & 0xFF);
        }
    }
}

pub fn box_blur(img: &mut Image, radius: i32, passes: usize) {
    if radius <= 0 || img.width <= 0 || img.height <= 0 {
        return;
    }
    let (w, h) = (img.width as usize, img.height as usize);
    let r = radius as usize;
    let mut tmp: Vec<u32> = vec![0; w * h];
    for _ in 0..passes {
        box_pass(&img.pixels, &mut tmp, w, h, 1, w, r);
        box_pass(&tmp, &mut img.pixels, h, w, w, 1, r);
    }
}

pub fn frosted(img: &Image, radius: i32) -> Image {
    if radius <= 0 {
        return img.clone();
    }
    let mut small = img.downscale2().downscale2();
    box_blur(&mut small, (radius / 6).max(1), 3);
    small.upscale_to(img.width, img.height)
}

fn mask_pass(src: &[u8], dst: &mut [u8], len: usize, count: usize, step: usize, line: usize, r: usize) {
    let div = (2 * r + 1) as u32;
    for l in 0..count {
        let base = l * line;
        let at = |i: isize| -> u32 {
            if i < 0 || i as usize >= len { 0 } else { src[base + i as usize * step] as u32 }
        };
        let mut sum: u32 = (-(r as isize)..=r as isize).map(at).sum();
        for i in 0..len as isize {
            dst[base + i as usize * step] = (sum / div) as u8;
            sum = sum + at(i + r as isize + 1) - at(i - r as isize);
        }
    }
}

pub fn blur_mask(mask: &mut Mask, radius: i32, passes: usize) {
    if radius <= 0 {
        return;
    }
    let (w, h) = (mask.width as usize, mask.height as usize);
    let mut tmp = vec![0u8; w * h];
    for _ in 0..passes {
        mask_pass(&mask.data, &mut tmp, w, h, 1, w, radius as usize);
        mask_pass(&tmp, &mut mask.data, h, w, w, 1, radius as usize);
    }
}
