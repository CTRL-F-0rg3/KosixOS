use vise::{Canvas, Color, Rect, vise};
use wire::{DECOR_SHADOWS, Decor};

use crate::wm::{TITLE_H, Window};

pub const SHADOW_PAD: i32 = 52;

pub fn bounds(r: Rect) -> Rect {
    Rect::new(r.x - SHADOW_PAD, r.y - SHADOW_PAD + 10, r.w + 2 * SHADOW_PAD, r.h + 2 * SHADOW_PAD + 6)
}

fn button_marks(c: &mut Canvas, i: usize, x: i32, y: i32, color: Color) {
    match i {
        0 => {
            c.line(x - 3, y - 3, x + 3, y + 3, 1, color);
            c.line(x + 3, y - 3, x - 3, y + 3, 1, color);
        }
        1 => c.fill_rect(Rect::new(x - 3, y, 7, 1), color),
        _ => {
            c.fill_rect(Rect::new(x - 3, y, 7, 1), color);
            c.fill_rect(Rect::new(x, y - 3, 1, 7), color);
        }
    }
}

pub struct Content<'a> {
    pub pixels: &'a [u32],
    pub stride: usize,
    pub w: i32,
    pub h: i32,
}

pub struct Style {
    pub focused: bool,
    pub hover_buttons: bool,
    pub tiled: bool,
    pub now: u64,
}

pub fn draw(c: &mut Canvas, w: &Window, d: &Decor, st: &Style, content: Option<Content>) {
    let r = w.rect;
    if r.w < 40 || r.h < TITLE_H {
        return;
    }
    let focused = st.focused;
    let col = Color;
    let alpha = w.alpha(st.now);
    let radius = if w.maximized { (d.radius as i32).min(10) } else { d.radius as i32 };
    let bar = w.title_bar();
    let lights = [col(d.close), col(d.minimize), col(d.maximize)];
    let shadow_a = if d.flags & DECOR_SHADOWS == 0 { 0 } else if focused { 175 } else { 110 };
    let border = if focused && st.tiled { col(d.accent).fade(150) } else { col(d.border) };
    let title_color = if focused { col(d.text) } else { col(d.text_dim) };
    c.faded(alpha, |c| {
        vise! { c =>
            shadow(r) { radius: radius; blur: if focused { 30 } else { 18 }; color: col(d.shadow).with_alpha(shadow_a); offset: 0, if focused { 12 } else { 6 }; }
            glass(r) { radius: radius; tint: col(d.glass); border: 1, border; }
            rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, TITLE_H - 1)) { radii: radius - 1, radius - 1, 0, 0; fill: col(d.surface).fade(if focused { 150 } else { 90 }); }
            rect(Rect::new(r.x, bar.bottom() - 1, r.w, 1)) { fill: col(d.border).fade(140); }
            text(&w.title) { inside: Rect::new(r.x + 84, r.y, r.w - 168, TITLE_H); align: center; size: 13; weight: medium; color: title_color; max_width: r.w - 168; }
        }
        for (i, (bx, by)) in w.buttons().iter().enumerate() {
            let fill = if focused || st.hover_buttons { lights[i] } else { col(d.idle) };
            vise! { c =>
                circle(*bx, *by, 6) { fill: fill; border: 1, Color::BLACK.with_alpha(40); }
            }
            if st.hover_buttons {
                button_marks(c, i, *bx, *by, Color::hex(0x2A1A3A).with_alpha(200));
            }
        }
        if let Some(content) = content {
            let area = w.content();
            let clip = Rect::new(area.x + 1, area.y, area.w - 2, area.h - 1);
            c.clipped(clip, |c| c.blit_raw(content.pixels, content.stride, Rect::new(area.x, area.y, content.w, content.h)));
        }
    });
}
