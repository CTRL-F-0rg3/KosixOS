use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use vise::global::Global;
use vise::{Canvas, Color, Mask, Path, Rect, vise};

use crate::apps::AppKind;
use crate::theme::Theme;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Glyph {
    Clock,
    Desktop,
    Document,
    Picture,
    Download,
    Music,
    Home,
    Disk,
    Back,
    Forward,
    Search,
    Grid,
    Tiles,
    Lock,
    Plus,
    Trash,
    Chip,
    Power,
}

struct Pen {
    path: Path,
    w: f32,
}

impl Pen {
    fn new(w: f32) -> Self {
        Pen { path: Path::new(), w }
    }

    fn line(mut self, pts: &[(f32, f32)]) -> Self {
        for seg in pts.windows(2) {
            self.path = self.path.append(Path::stroke_line(seg[0].0, seg[0].1, seg[1].0, seg[1].1, self.w));
        }
        for &(x, y) in pts {
            self.path = self.path.append(Path::circle(x, y, self.w / 2.0));
        }
        self
    }

    fn ring(mut self, cx: f32, cy: f32, r: f32) -> Self {
        self.path = self.path.append(Path::ring(cx, cy, r, self.w));
        self
    }

    fn dot(mut self, cx: f32, cy: f32, r: f32) -> Self {
        self.path = self.path.append(Path::circle(cx, cy, r));
        self
    }

    fn arc(self, cx: f32, cy: f32, r: f32) -> Self {
        let pts: Vec<(f32, f32)> = (0..=20)
            .map(|i| {
                let a = (40.0 + 280.0 * i as f32 / 20.0) * core::f32::consts::PI / 180.0;
                (cx + r * libm::sinf(a), cy - r * libm::cosf(a))
            })
            .collect();
        self.line(&pts)
    }

    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Self {
        self.line(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)])
    }
}

fn build(g: Glyph) -> Path {
    let p = Pen::new(1.8);
    let pen = match g {
        Glyph::Clock => p.ring(12.0, 12.0, 8.0).line(&[(12.0, 7.5), (12.0, 12.0), (15.0, 14.0)]),
        Glyph::Desktop => p.rect(3.5, 4.5, 17.0, 11.5).line(&[(9.0, 19.5), (15.0, 19.5)]).line(&[(12.0, 16.0), (12.0, 19.5)]),
        Glyph::Document => p
            .line(&[(6.0, 3.5), (14.0, 3.5), (18.5, 8.0), (18.5, 20.5), (6.0, 20.5), (6.0, 3.5)])
            .line(&[(14.0, 3.5), (14.0, 8.0), (18.5, 8.0)])
            .line(&[(9.0, 13.0), (15.0, 13.0)])
            .line(&[(9.0, 16.5), (15.0, 16.5)]),
        Glyph::Picture => p
            .rect(3.5, 5.0, 17.0, 14.0)
            .line(&[(4.0, 17.0), (9.5, 11.5), (13.0, 15.0), (15.5, 12.5), (20.0, 17.0)])
            .ring(15.5, 8.8, 1.4),
        Glyph::Download => p.line(&[(12.0, 4.0), (12.0, 15.0)]).line(&[(7.5, 10.5), (12.0, 15.0), (16.5, 10.5)]).line(&[(5.0, 19.5), (19.0, 19.5)]),
        Glyph::Music => p.line(&[(9.0, 17.0), (9.0, 5.5), (18.0, 4.0), (18.0, 15.5)]).ring(7.0, 17.5, 2.2).ring(16.0, 16.0, 2.2),
        Glyph::Home => p.line(&[(4.0, 11.0), (12.0, 4.5), (20.0, 11.0)]).line(&[(6.5, 9.5), (6.5, 19.5), (17.5, 19.5), (17.5, 9.5)]),
        Glyph::Disk => p.rect(3.5, 7.0, 17.0, 10.0).dot(16.5, 12.0, 1.3).line(&[(6.5, 12.0), (11.0, 12.0)]),
        Glyph::Back => Pen::new(2.2).line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]),
        Glyph::Forward => Pen::new(2.2).line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
        Glyph::Search => p.ring(10.5, 10.5, 6.0).line(&[(15.0, 15.0), (20.0, 20.0)]),
        Glyph::Grid => Pen::new(0.0).dot(6.0, 6.0, 2.2).dot(12.0, 6.0, 2.2).dot(18.0, 6.0, 2.2).dot(6.0, 12.0, 2.2).dot(12.0, 12.0, 2.2).dot(18.0, 12.0, 2.2).dot(6.0, 18.0, 2.2).dot(12.0, 18.0, 2.2).dot(18.0, 18.0, 2.2),
        Glyph::Tiles => p.rect(3.5, 4.5, 7.5, 15.0).rect(13.0, 4.5, 7.5, 6.5).rect(13.0, 13.0, 7.5, 6.5),
        Glyph::Plus => Pen::new(2.0).line(&[(12.0, 5.0), (12.0, 19.0)]).line(&[(5.0, 12.0), (19.0, 12.0)]),
        Glyph::Trash => p
            .line(&[(4.5, 6.5), (19.5, 6.5)])
            .line(&[(9.5, 6.5), (9.5, 4.0), (14.5, 4.0), (14.5, 6.5)])
            .line(&[(6.5, 6.5), (7.5, 20.0), (16.5, 20.0), (17.5, 6.5)])
            .line(&[(10.5, 10.0), (10.5, 16.5)])
            .line(&[(13.5, 10.0), (13.5, 16.5)]),
        Glyph::Chip => p
            .rect(6.5, 6.5, 11.0, 11.0)
            .rect(9.5, 9.5, 5.0, 5.0)
            .line(&[(9.5, 3.5), (9.5, 6.5)])
            .line(&[(14.5, 3.5), (14.5, 6.5)])
            .line(&[(9.5, 17.5), (9.5, 20.5)])
            .line(&[(14.5, 17.5), (14.5, 20.5)])
            .line(&[(3.5, 9.5), (6.5, 9.5)])
            .line(&[(3.5, 14.5), (6.5, 14.5)])
            .line(&[(17.5, 9.5), (20.5, 9.5)])
            .line(&[(17.5, 14.5), (20.5, 14.5)]),
        Glyph::Power => Pen::new(2.0).line(&[(12.0, 3.5), (12.0, 11.5)]).arc(12.0, 13.0, 7.0),
        Glyph::Lock => p.rect(5.0, 11.0, 14.0, 9.5).line(&[(8.0, 11.0), (8.0, 8.0)]).line(&[(16.0, 11.0), (16.0, 8.0)]).ring(12.0, 8.0, 4.0).dot(12.0, 15.5, 1.4),
    };
    pen.path
}

static GLYPHS: Global<BTreeMap<(Glyph, i32), Mask>> = Global::new();

pub fn glyph(g: Glyph, size: i32) -> &'static Mask {
    let map = GLYPHS.get_or_init(BTreeMap::new);
    let m = map.entry((g, size)).or_insert_with(|| build(g).rasterize(size, size, size as f32 / 24.0));
    unsafe { &*(m as *const Mask) }
}

pub fn draw_glyph(c: &mut Canvas, g: Glyph, rect: Rect, color: Color) {
    let size = rect.w.min(rect.h);
    let m = glyph(g, size);
    vise! { c =>
        mask(m) { center_in: rect; fill: color; }
    }
}

pub fn folder(c: &mut Canvas, r: Rect, theme: &Theme) {
    let p = theme.palette;
    let back = p.folder_back.mix(theme.accent, 90);
    let front_top = p.folder_front.mix(theme.accent, 70);
    let front_bottom = back.lighten(30);
    let tab = Rect::new(r.x + r.w / 12, r.y + r.h * 2 / 12, r.w * 5 / 12, r.h / 6);
    let body = Rect::new(r.x + r.w / 12, r.y + r.h * 3 / 12, r.w * 10 / 12, r.h * 7 / 12);
    let front = Rect::new(r.x + r.w / 12, r.y + r.h * 4 / 12, r.w * 10 / 12, r.h * 6 / 12);
    let rad = (r.w / 14).max(3);
    vise! { c =>
        shadow(front) { radius: rad; blur: 6; color: p.shadow.with_alpha(90); offset: 0, 3; }
        rect(tab) { radius: rad; fill: back.darken(20); }
        rect(body) { radius: rad; fill: back; }
        rect(front) { radius: rad; gradient: front_top, front_bottom; border: 1, Color::WHITE.with_alpha(60); }
    }
}

pub fn document(c: &mut Canvas, r: Rect, theme: &Theme, name: &str) {
    let page = Rect::new(r.x + r.w * 22 / 100, r.y + r.h * 12 / 100, r.w * 56 / 100, r.h * 74 / 100);
    let paper = if theme.palette.dark { Color::hex(0xF1ECFF) } else { Color::WHITE };
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_uppercase();
    let badge_color = match ext.as_str() {
        "RS" => Color::hex(0xF97316),
        "LUA" => Color::hex(0x6366F1),
        "ELF" | "EFI" | "SYS" => Color::hex(0x64748B),
        _ => theme.accent,
    };
    let line_w = page.w * 6 / 10;
    vise! { c =>
        shadow(page) { radius: 4; blur: 6; color: theme.palette.shadow.with_alpha(110); offset: 0, 3; }
        rect(page) { radius: 4; fill: paper; }
        for i in 0..4 {
            rect(Rect::new(page.x + page.w / 5, page.y + page.h / 5 + i * page.h / 9, if i == 3 { line_w / 2 } else { line_w }, 2)) {
                fill: Color::hex(0xC4B8E8);
            }
        }
        if !ext.is_empty() && ext.len() <= 4 {
            let badge = Rect::new(page.x - page.w / 8, page.bottom() - page.h * 36 / 100, page.w * 3 / 4, page.h / 4);
            rect(badge) { radius: 3; fill: badge_color; }
            text(&ext) { inside: badge; align: center; size: (badge.h * 6 / 10).max(8) as u16; weight: bold; color: Color::WHITE; }
        }
    }
}

pub fn app_tile(c: &mut Canvas, r: Rect, kind: AppKind, theme: &Theme) {
    let (top, bottom) = match kind {
        AppKind::Files => (Color::hex(0x8B5CF6), Color::hex(0x5B21B6)),
        AppKind::Terminal => (Color::hex(0x3B2F5C), Color::hex(0x1A1330)),
        AppKind::Notes => (Color::hex(0xF0ABFC), Color::hex(0xA855F7)),
        AppKind::Monitor => (Color::hex(0x2DD4BF), Color::hex(0x0E7490)),
        AppKind::Settings => (Color::hex(0xF472B6), Color::hex(0x7C3AED)),
        AppKind::About => (Color::hex(0xC4B5FD), Color::hex(0x6D28D9)),
    };
    let top = top.mix(theme.accent, 50);
    let rad = r.w * 26 / 100;
    let inner = r.inset(r.w * 22 / 100);
    vise! { c =>
        shadow(r) { radius: rad; blur: 8; color: theme.palette.shadow.with_alpha(120); offset: 0, 3; }
        rect(r) { radius: rad; gradient: top, bottom; border: 1, Color::WHITE.with_alpha(45); }
    }
    match kind {
        AppKind::Files => {
            let w = inner.w;
            let tab = Rect::new(inner.x, inner.y + w / 8, w * 5 / 12, w / 5);
            let body = Rect::new(inner.x, inner.y + w / 4, w, w * 13 / 20);
            vise! { c =>
                rect(tab) { radius: 3; fill: Color::WHITE.with_alpha(200); }
                rect(body) { radius: 4; gradient: Color::WHITE, Color::hex(0xE9D5FF); }
            }
        }
        AppKind::Terminal => {
            vise! { c =>
                text(">_") { inside: inner; align: center; size: (inner.h * 7 / 10) as u16; weight: bold; color: Color::hex(0xC4B5FD); }
            }
        }
        AppKind::Notes => {
            let page = inner.inset(inner.w / 12);
            vise! { c =>
                rect(page) { radius: 3; fill: Color::WHITE; }
                for i in 0..3 {
                    rect(Rect::new(page.x + page.w / 6, page.y + page.h / 4 + i * page.h / 5, page.w * 2 / 3, 2)) { fill: Color::hex(0xA855F7); }
                }
            }
        }
        AppKind::Monitor => {
            let bw = inner.w / 5;
            vise! { c =>
                for (i, hgt) in [40, 75, 55, 95].iter().enumerate() {
                    let bh = inner.h * hgt / 100;
                    rect(Rect::new(inner.x + i as i32 * (bw + bw / 3), inner.bottom() - bh, bw, bh)) { radius: 2; fill: Color::WHITE.with_alpha(230); }
                }
            }
        }
        AppKind::Settings => {
            let k = (inner.w / 7).max(3);
            vise! { c =>
                for (i, pos) in [30, 70, 45].iter().enumerate() {
                    let y = inner.y + inner.h * (1 + 2 * i as i32) / 6;
                    rect(Rect::new(inner.x, y - 1, inner.w, 3)) { radius: 1; fill: Color::WHITE.with_alpha(150); }
                    circle(inner.x + inner.w * pos / 100, y, k) { fill: Color::WHITE; border: 1, Color::hex(0x7C3AED).with_alpha(120); }
                }
            }
        }
        AppKind::About => {
            let lw = inner.w + inner.w / 3;
            crate::axolotl::draw(c, inner.x - inner.w / 6, inner.y + (inner.h - crate::axolotl::height_for(lw)) / 2, lw, None);
        }
    }
}

