//! 2D graphics for KosixOS: an ARGB [`Canvas`] with rounded rectangles,
//! gradients, frosted glass, shadows, text, vector paths, SVG and images,
//! plus the [`vise!`] and [`palette!`] macros. It needs no window system,
//! so the compositor, the desktop and applications all draw with it.

#![no_std]

extern crate alloc;

pub mod blur;
pub mod canvas;
pub mod color;
pub mod corner;
pub mod dsl;
pub mod geom;
pub mod global;
pub mod image;
pub mod path;
pub mod shadow;
pub mod svg;
pub mod text;

pub use canvas::{Canvas, Paint};
pub use color::{Color, pct};
pub use geom::{Point, Radii, Rect};
pub use image::{Image, Mask};
pub use path::Path;
pub use text::{Align, Weight};
pub use vise_macros::{palette, vise};

pub mod anim {
    pub fn ease_out_cubic(t: i32) -> i32 {
        let t = t.clamp(0, 1024) as i64;
        let inv = 1024 - t;
        (1024 - inv * inv * inv / (1024 * 1024)) as i32
    }

    pub fn progress(start_ms: u64, now_ms: u64, duration_ms: u64) -> i32 {
        if duration_ms == 0 || now_ms >= start_ms + duration_ms {
            return 1024;
        }
        ((now_ms.saturating_sub(start_ms)) * 1024 / duration_ms) as i32
    }
}
