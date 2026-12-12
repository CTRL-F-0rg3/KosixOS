use vise::global::Global;
use vise::{Canvas, Color, Mask, Path, Rect};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Cursor {
    Arrow,
    Move,
    ResizeH,
    ResizeV,
    ResizeNwse,
    ResizeNesw,
    Hand,
    Text,
}

pub const CURSOR_SIZE: i32 = 32;

static CURSORS: Global<alloc::collections::BTreeMap<Cursor, (Mask, Mask, i32, i32)>> = Global::new();

fn arrow_head(x: f32, y: f32, ang: f32, len: f32, w: f32) -> Path {
    let (s, c) = (libm::sinf(ang), libm::cosf(ang));
    let tip = (x, y);
    let back = (x - c * len, y - s * len);
    let l = (back.0 - s * w, back.1 + c * w);
    let r = (back.0 + s * w, back.1 - c * w);
    Path::polygon(&[tip, l, r])
}

fn double_arrow(ax: f32, ay: f32, bx: f32, by: f32, width: f32) -> Path {
    let ang = libm::atan2f(by - ay, bx - ax);
    let pi = core::f32::consts::PI;
    let (dx, dy) = (libm::cosf(ang) * 5.0, libm::sinf(ang) * 5.0);
    Path::stroke_line(ax + dx, ay + dy, bx - dx, by - dy, width)
        .append(arrow_head(bx, by, ang, 6.5 + width, 4.0 + width))
        .append(arrow_head(ax, ay, ang + pi, 6.5 + width, 4.0 + width))
}

fn cursor_shape(kind: Cursor, grow: f32) -> (Path, i32, i32) {
    let c = 16.0;
    match kind {
        Cursor::Text => {
            let path = Path::stroke_line(c, 6.0, c, 26.0, 1.6 + grow * 2.0)
                .append(Path::stroke_line(c - 4.0, 6.0, c + 4.0, 6.0, 1.6 + grow * 2.0))
                .append(Path::stroke_line(c - 4.0, 26.0, c + 4.0, 26.0, 1.6 + grow * 2.0));
            (path, 16, 16)
        }
        Cursor::Arrow | Cursor::Hand => {
            let pts = [(4.0, 3.0), (4.0, 21.0), (8.6, 16.8), (11.6, 23.6), (14.4, 22.4), (11.4, 15.8), (17.6, 15.6)];
            let path = if grow > 0.0 {
                let mut p = Path::polygon(&pts);
                for w in pts.windows(2) {
                    p = p.append(Path::stroke_line(w[0].0, w[0].1, w[1].0, w[1].1, grow * 2.0));
                }
                p = p.append(Path::stroke_line(pts[6].0, pts[6].1, pts[0].0, pts[0].1, grow * 2.0));
                for &(x, y) in pts.iter() {
                    p = p.append(Path::circle(x, y, grow));
                }
                p
            } else {
                Path::polygon(&pts)
            };
            (path, 4, 3)
        }
        Cursor::ResizeH => (double_arrow(c - 10.0, c, c + 10.0, c, 1.6 + grow * 2.0), 16, 16),
        Cursor::ResizeV => (double_arrow(c, c - 10.0, c, c + 10.0, 1.6 + grow * 2.0), 16, 16),
        Cursor::ResizeNwse => (double_arrow(c - 7.5, c - 7.5, c + 7.5, c + 7.5, 1.6 + grow * 2.0), 16, 16),
        Cursor::ResizeNesw => (double_arrow(c + 7.5, c - 7.5, c - 7.5, c + 7.5, 1.6 + grow * 2.0), 16, 16),
        Cursor::Move => (
            double_arrow(c - 10.0, c, c + 10.0, c, 1.6 + grow * 2.0).append(double_arrow(c, c - 10.0, c, c + 10.0, 1.6 + grow * 2.0)),
            16,
            16,
        ),
    }
}

pub fn cursor_hotspot(kind: Cursor) -> (i32, i32) {
    let (_, hx, hy) = cursor_shape(kind, 0.0);
    (hx, hy)
}

pub fn cursor_rect(kind: Cursor, x: i32, y: i32) -> Rect {
    let (hx, hy) = cursor_hotspot(kind);
    Rect::new(x - hx - 2, y - hy - 2, CURSOR_SIZE + 4, CURSOR_SIZE + 6)
}

pub fn draw_cursor(c: &mut Canvas, kind: Cursor, x: i32, y: i32, accent: Color) {
    let map = CURSORS.get_or_init(alloc::collections::BTreeMap::new);
    let entry = map.entry(kind).or_insert_with(|| {
        let (fill, hx, hy) = cursor_shape(kind, 0.0);
        let (outline, _, _) = cursor_shape(kind, 1.3);
        (fill.rasterize(CURSOR_SIZE, CURSOR_SIZE, 1.0), outline.rasterize(CURSOR_SIZE, CURSOR_SIZE, 1.0), hx, hy)
    });
    let (fill, outline, hx, hy) = (&entry.0, &entry.1, entry.2, entry.3);
    let (ox, oy) = (x - hx, y - hy);
    let body = if kind == Cursor::Hand { accent.lighten(60) } else { Color::WHITE };
    c.draw_mask(outline, ox + 1, oy + 2, Color::BLACK.with_alpha(70));
    c.draw_mask(outline, ox, oy, Color::hex(0x120A24));
    c.draw_mask(fill, ox, oy, body);
}
