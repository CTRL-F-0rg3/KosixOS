use vise::{Canvas, Color, Paint, Radii, Rect, vise};
use wire::{DECOR_BUTTONS_RIGHT, DECOR_SHADOWS, Decor, Decoration, LOOK_FROSTED, LOOK_TITLE_LEFT, STYLE_BLUR_BEHIND, STYLE_NO_SHADOW, WindowLook};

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
    pub look: Option<WindowLook>,
    pub opacity: u8,
}

fn tri(stops: [u32; 3], at: u8) -> Paint {
    Paint::Tri { vertical: true, from: Color(stops[0]), mid: Color(stops[1]), to: Color(stops[2]), at }
}

fn title_area(r: Rect, d: &Decor, look: Option<&WindowLook>) -> (Rect, vise::Align) {
    match look {
        Some(l) if l.flags & LOOK_TITLE_LEFT != 0 => {
            if d.flags & DECOR_BUTTONS_RIGHT != 0 {
                (Rect::new(r.x + 14, r.y, r.w - 98, TITLE_H), vise::Align::Left)
            } else {
                (Rect::new(r.x + 76, r.y, r.w - 90, TITLE_H), vise::Align::Left)
            }
        }
        _ => (Rect::new(r.x + 84, r.y, r.w - 168, TITLE_H), vise::Align::Center),
    }
}

fn frame(c: &mut Canvas, r: Rect, radius: i32, d: &Decor, look: Option<&WindowLook>, focused: bool, border: Color) {
    let header = Rect::new(r.x + 1, r.y + 1, r.w - 2, TITLE_H - 1);
    match look {
        Some(l) => {
            if l.flags & LOOK_FROSTED != 0 {
                c.fill_rounded(r, radius, Paint::Glass(Color::TRANSPARENT));
            }
            c.fill_rounded(r, radius, tri(l.body, l.body_at));
            c.faded(if focused { 255 } else { 150 }, |c| c.fill_rounded(header, Radii::top(radius - 1), tri(l.header, l.header_at)));
            c.fill_rect(Rect::new(r.x + 1, r.y + TITLE_H - 1, r.w - 2, 1), Color(l.separator));
            c.stroke_rounded(r, radius, 1, border);
        }
        None => {
            let col = Color;
            vise! { c =>
                glass(r) { radius: radius; tint: col(d.glass); border: 1, border; }
                rect(header) { radii: radius - 1, radius - 1, 0, 0; fill: col(d.surface).fade(if focused { 150 } else { 90 }); }
                rect(Rect::new(r.x, r.y + TITLE_H - 1, r.w, 1)) { fill: col(d.border).fade(140); }
            }
        }
    }
}

fn system_chrome(c: &mut Canvas, w: &Window, d: &Decor, st: &Style, radius: i32) {
    let r = w.rect;
    let col = Color;
    let focused = st.focused;
    let look = st.look.as_ref();
    let lights = [col(d.close), col(d.minimize), col(d.maximize)];
    let border = if focused && st.tiled { col(d.accent).fade(150) } else { col(look.map_or(d.border, |l| l.border)) };
    let title_color = if focused { col(look.map_or(d.text, |l| l.title)) } else { col(d.text_dim) };
    let (title_rect, title_align) = title_area(r, d, look);
    frame(c, r, radius, d, look, focused, border);
    vise! { c =>
        text(&w.title) { inside: title_rect; align: title_align; size: 13; weight: medium; color: title_color; max_width: title_rect.w; }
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
}

fn wants_shadow(w: &Window, d: &Decor) -> bool {
    d.flags & DECOR_SHADOWS != 0 && w.decoration() != Decoration::None && w.style.flags & STYLE_NO_SHADOW == 0
}

pub fn draw(c: &mut Canvas, w: &Window, d: &Decor, st: &Style, content: Option<Content>) {
    let r = w.rect;
    if r.w < 40 || r.h < w.header().max(8) {
        return;
    }
    let focused = st.focused;
    let col = Color;
    let alpha = ((w.alpha(st.now) as u32 * st.opacity as u32 + 127) / 255) as u8;
    let base_radius = st.look.as_ref().map_or(d.radius, |l| l.radius) as i32;
    let radius = match w.decoration() {
        Decoration::None => 0,
        _ if w.maximized => base_radius.min(10),
        _ => base_radius,
    };
    c.faded(alpha, |c| {
        if wants_shadow(w, d) {
            let shadow_a = if focused { 175 } else { 110 };
            vise! { c =>
                shadow(r) { radius: radius; blur: if focused { 30 } else { 18 }; color: col(d.shadow).with_alpha(shadow_a); offset: 0, if focused { 12 } else { 6 }; }
            }
        }
        if w.decoration() == Decoration::System {
            system_chrome(c, w, d, st, radius);
        }
        let area = w.content();
        if w.style.flags & STYLE_BLUR_BEHIND != 0 {
            let corners = if w.decoration() == Decoration::System { Radii { tl: 0, tr: 0, br: radius - 1, bl: radius - 1 } } else { Radii::all(radius) };
            let inner = if w.decoration() == Decoration::System { Rect::new(area.x + 1, area.y, area.w - 2, area.h - 1) } else { area };
            c.fill_rounded(inner, corners, Paint::Glass(Color::TRANSPARENT));
        }
        if let Some(content) = content {
            let clip = match w.decoration() {
                Decoration::System => Rect::new(area.x + 1, area.y, area.w - 2, area.h - 1),
                _ => area,
            };
            c.clipped(clip, |c| c.blit_raw(content.pixels, content.stride, Rect::new(area.x, area.y, content.w, content.h)));
        }
    });
}
