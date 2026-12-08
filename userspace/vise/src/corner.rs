use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::geom::{Radii, Rect};
use crate::global::Global;

static CORNERS: Global<BTreeMap<i32, Vec<u8>>> = Global::new();

fn build(r: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity((r * r) as usize);
    let rf = r as f32;
    for j in 0..r {
        for i in 0..r {
            let mut acc = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = rf - (i as f32 + (sx as f32 + 0.5) / 4.0);
                    let dy = rf - (j as f32 + (sy as f32 + 0.5) / 4.0);
                    if dx * dx + dy * dy <= rf * rf {
                        acc += 1;
                    }
                }
            }
            out.push(((acc * 255 + 8) / 16) as u8);
        }
    }
    out
}

pub fn corner(r: i32) -> &'static [u8] {
    let map = CORNERS.get_or_init(BTreeMap::new);
    let v = map.entry(r).or_insert_with(|| build(r));
    unsafe { core::slice::from_raw_parts(v.as_ptr(), v.len()) }
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub rect: Rect,
    pub radii: Radii,
    tl: &'static [u8],
    tr: &'static [u8],
    br: &'static [u8],
    bl: &'static [u8],
}

impl Shape {
    pub fn new(rect: Rect, radii: Radii) -> Self {
        let radii = radii.clamp(&rect);
        Shape {
            rect,
            radii,
            tl: corner(radii.tl),
            tr: corner(radii.tr),
            br: corner(radii.br),
            bl: corner(radii.bl),
        }
    }

    #[inline]
    pub fn row_band(&self, y: i32) -> bool {
        let top = self.radii.tl.max(self.radii.tr);
        let bottom = self.radii.bl.max(self.radii.br);
        y < self.rect.y + top || y >= self.rect.bottom() - bottom
    }

    #[inline]
    pub fn coverage(&self, x: i32, y: i32) -> u32 {
        let r = &self.rect;
        if !r.contains(x, y) {
            return 0;
        }
        let (dx_l, dx_r) = (x - r.x, r.right() - 1 - x);
        let (dy_t, dy_b) = (y - r.y, r.bottom() - 1 - y);
        let lookup = |m: &[u8], rad: i32, dx: i32, dy: i32| -> u32 {
            if dx < rad && dy < rad { m[(dy * rad + dx) as usize] as u32 } else { 255 }
        };
        if dy_t < self.radii.tl.max(self.radii.tr) {
            if dx_l < self.radii.tl {
                return lookup(self.tl, self.radii.tl, dx_l, dy_t);
            }
            if dx_r < self.radii.tr {
                return lookup(self.tr, self.radii.tr, dx_r, dy_t);
            }
        }
        if dy_b < self.radii.bl.max(self.radii.br) {
            if dx_l < self.radii.bl {
                return lookup(self.bl, self.radii.bl, dx_l, dy_b);
            }
            if dx_r < self.radii.br {
                return lookup(self.br, self.radii.br, dx_r, dy_b);
            }
        }
        255
    }
}
