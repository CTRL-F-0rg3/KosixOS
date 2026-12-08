use alloc::format;
use alloc::string::String;

use vise::{Canvas, Rect, vise};

use super::{App, AppKind, Ctx};
use crate::axolotl;
use crate::storage::human_size;

pub struct About;

impl About {
    pub fn new() -> Self {
        About
    }
}

impl App for About {
    fn kind(&self) -> AppKind {
        AppKind::About
    }

    fn default_size(&self) -> (i32, i32) {
        (420, 380)
    }

    fn min_size(&self) -> (i32, i32) {
        (420, 380)
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        let t = ctx.theme;
        let p = t.palette;
        let logo_w = 170;
        let info = rt::dev::sysinfo();
        let rows = [
            ("Wersja", format!("KosixOS 0.1 · {}", p.name)),
            ("Jądro", String::from("mikrojądro x86_64 · USB xHCI · AHCI")),
            ("Grafika", format!("vgpu · vise · {}×{}", ctx.stats.width, ctx.stats.height)),
            ("Pamięć", human_size(info.mem_total)),
        ];
        vise! { c =>
            rect(Rect::new(area.x, area.y, area.w, 150)) { gradient: t.accent.with_alpha(60), t.accent.with_alpha(0); }
            {
                axolotl::draw(c, area.x + (area.w - logo_w) / 2, area.y + 22, logo_w, None);
            }
            text("Kosix OS") { inside: Rect::new(area.x, area.y + 140, area.w, 34); align: center; size: 24; weight: bold; color: p.text; }
            text("lekki system z mikrojądrem") { inside: Rect::new(area.x, area.y + 172, area.w, 20); align: center; size: 12; color: p.text_dim; }
            for (i, (k, v)) in rows.iter().enumerate() {
                let y = area.y + 210 + i as i32 * 26;
                text(k) { inside: Rect::new(area.x, y, area.w / 2 - 70, 22); align: right; size: 12; weight: bold; color: p.text_faint; }
                text(v) { at: area.x + area.w / 2 - 56, y + 2; size: 12; color: p.text; }
            }
        }
    }
}
