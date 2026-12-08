use vise::{Canvas, Color, Rect, vise};

use crate::apps::Ctx;
use crate::theme::Theme;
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

pub fn draw(c: &mut Canvas, w: &mut Window, t: &Theme, focused: bool, hover_buttons: bool, tiled: bool, ctx: &mut Ctx) {
    let p = t.palette;
    let r = w.rect;
    if r.w < 40 || r.h < TITLE_H {
        return;
    }
    let alpha = w.alpha(ctx.now);
    let radius = if w.maximized { t.radius.min(10) } else { t.radius };
    let title = w.app.title();
    let bar = w.title_bar();
    let lights = [p.close, p.minimize, p.maximize];
    let idle = if p.dark { Color::WHITE.with_alpha(46) } else { p.text_faint.with_alpha(90) };
    let shadow_a = if !ctx.prefs.shadows { 0 } else if focused { 175 } else { 110 };
    let border = if focused && tiled { t.accent.fade(150) } else { p.border };
    c.faded(alpha, |c| {
        vise! { c =>
            shadow(r) { radius: radius; blur: if focused { 30 } else { 18 }; color: p.shadow.with_alpha(shadow_a); offset: 0, if focused { 12 } else { 6 }; }
            glass(r) { radius: radius; tint: t.window_glass(); border: 1, border; }
            rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, TITLE_H - 1)) { radii: radius - 1, radius - 1, 0, 0; fill: p.surface.fade(if focused { 150 } else { 90 }); }
            rect(Rect::new(r.x, bar.bottom() - 1, r.w, 1)) { fill: p.border.fade(140); }
            text(&title) { inside: Rect::new(r.x + 84, r.y, r.w - 168, TITLE_H); align: center; size: 13; weight: medium; color: if focused { p.text } else { p.text_dim }; max_width: r.w - 168; }
        }
        for (i, (bx, by)) in w.buttons().iter().enumerate() {
            let col = if focused || hover_buttons { lights[i] } else { idle };
            vise! { c =>
                circle(*bx, *by, 6) { fill: col; border: 1, Color::BLACK.with_alpha(40); }
            }
            if hover_buttons {
                button_marks(c, i, *bx, *by, Color::hex(0x2A1A3A).with_alpha(200));
            }
        }
        let content = w.content();
        let clip = Rect::new(content.x + 1, content.y, content.w - 2, content.h - 1);
        c.clipped(clip, |c| w.app.draw(c, content, ctx));
    });
}
