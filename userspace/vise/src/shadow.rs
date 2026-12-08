use alloc::collections::BTreeMap;

use crate::blur::blur_mask;
use crate::corner::Shape;
use crate::geom::{Radii, Rect};
use crate::global::Global;
use crate::image::Mask;

pub struct ShadowMask {
    pub mask: Mask,
    pub pad: i32,
}

static SHADOWS: Global<BTreeMap<(i32, i32), ShadowMask>> = Global::new();

fn build(radius: i32, blur: i32) -> ShadowMask {
    let pad = blur * 2;
    let core = 2 * radius + 4;
    let size = core + 2 * pad;
    let mut mask = Mask::new(size, size);
    let shape = Shape::new(Rect::new(pad, pad, core, core), Radii::all(radius));
    for y in 0..size {
        for x in 0..size {
            mask.data[(y * size + x) as usize] = shape.coverage(x, y) as u8;
        }
    }
    blur_mask(&mut mask, (blur * 2 / 3).max(1), 3);
    ShadowMask { mask, pad }
}

pub fn shadow_mask(radius: i32, blur: i32) -> &'static ShadowMask {
    let map = SHADOWS.get_or_init(BTreeMap::new);
    let m = map.entry((radius, blur)).or_insert_with(|| build(radius, blur));
    unsafe { &*(m as *const ShadowMask) }
}
