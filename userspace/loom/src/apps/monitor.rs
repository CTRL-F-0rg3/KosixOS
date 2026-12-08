use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;

use rt::dev::{SysInfo, sysinfo};
use vise::{Canvas, Color, Rect, vise};

use super::{App, AppKind, Ctx};
use crate::storage::human_size;
use crate::ui;

const HISTORY: usize = 60;

pub struct Monitor {
    info: SysInfo,
    mem: VecDeque<u32>,
    frames: VecDeque<u32>,
    last: u64,
}

impl Monitor {
    pub fn new() -> Self {
        Monitor { info: sysinfo(), mem: VecDeque::new(), frames: VecDeque::new(), last: 0 }
    }

    fn push(q: &mut VecDeque<u32>, v: u32) {
        q.push_back(v);
        while q.len() > HISTORY {
            q.pop_front();
        }
    }
}

fn spark(c: &mut Canvas, r: Rect, data: &VecDeque<u32>, max: u32, color: Color) {
    if data.is_empty() {
        return;
    }
    let bw = (r.w / HISTORY as i32).max(2);
    let start = r.right() - data.len() as i32 * bw;
    for (i, &v) in data.iter().enumerate() {
        let h = ((v as i64 * r.h as i64) / max.max(1) as i64).clamp(2, r.h as i64) as i32;
        let x = start + i as i32 * bw;
        let a = 90 + (i as u32 * 165 / HISTORY as u32) as u8;
        vise! { c =>
            rect(Rect::new(x, r.bottom() - h, bw - 1, h)) { radius: 1; fill: color.with_alpha(a); }
        }
    }
}

fn stat_card(c: &mut Canvas, r: Rect, title: &str, value: &str, sub: &str, ctx: &Ctx) {
    let p = ctx.theme.palette;
    ui::card(c, r, ctx.theme);
    vise! { c =>
        text(title) { at: r.x + 14, r.y + 12; size: 11; weight: bold; color: p.text_faint; }
        text(value) { at: r.x + 14, r.y + 30; size: 20; weight: bold; color: p.text; max_width: r.w - 28; }
        text(sub) { at: r.x + 14, r.y + 58; size: 11; color: p.text_dim; max_width: r.w - 28; }
    }
}

impl App for Monitor {
    fn kind(&self) -> AppKind {
        AppKind::Monitor
    }

    fn default_size(&self) -> (i32, i32) {
        (600, 440)
    }

    fn min_size(&self) -> (i32, i32) {
        (520, 400)
    }

    fn tick_interval(&self) -> Option<u64> {
        Some(1000)
    }

    fn tick(&mut self, ctx: &mut Ctx) -> bool {
        if ctx.now < self.last + 1000 && !self.mem.is_empty() {
            return false;
        }
        self.last = ctx.now;
        self.info = sysinfo();
        let used = self.info.mem_total - self.info.mem_free;
        Self::push(&mut self.mem, (used / 1024) as u32);
        Self::push(&mut self.frames, ctx.stats.frame_us as u32);
        true
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        let t = ctx.theme;
        let p = t.palette;
        let pad = 16;
        let i = self.info;
        let used = i.mem_total - i.mem_free;
        let pct = (used * 100 / i.mem_total.max(1)) as i32;
        let mem_card = Rect::new(area.x + pad, area.y + pad, area.w - 2 * pad, 150);
        let bar = Rect::new(mem_card.x + 16, mem_card.y + 62, mem_card.w - 32, 8);
        let chart = Rect::new(mem_card.x + 16, mem_card.y + 80, mem_card.w - 32, 56);
        let cw = (area.w - 2 * pad - 24) / 3;
        let row1 = area.y + pad + 162;
        let row2 = row1 + 96;
        let up = i.uptime_ns / 1_000_000_000;
        let mem_text = format!("{} / {}", human_size(used), human_size(i.mem_total));
        let disk = if ctx.storage.model.is_empty() { String::from("brak") } else { ctx.storage.model.clone() };
        let frame_ms = format!("{}.{} ms", ctx.stats.frame_us / 1000, ctx.stats.frame_us / 100 % 10);
        ui::card(c, mem_card, t);
        vise! { c =>
            text("PAMIĘĆ") { at: mem_card.x + 16, mem_card.y + 12; size: 11; weight: bold; color: p.text_faint; }
            text(&mem_text) { at: mem_card.x + 16, mem_card.y + 28; size: 20; weight: bold; color: p.text; }
            text(&format!("{pct}%")) { inside: Rect::new(mem_card.x, mem_card.y + 28, mem_card.w - 16, 26); align: right; size: 18; weight: bold; color: t.accent.lighten(50); }
            rect(bar) { radius: 4; fill: p.surface_hover; }
            rect(Rect::new(bar.x, bar.y, bar.w * pct / 100, bar.h)) { radius: 4; hgradient: t.accent.lighten(40), t.accent; }
        }
        spark(c, chart, &self.mem, (i.mem_total / 1024) as u32 / 4 + self.mem.iter().copied().max().unwrap_or(1), t.accent);
        stat_card(c, Rect::new(area.x + pad, row1, cw, 84), "CZAS PRACY", &format!("{}:{:02}:{:02}", up / 3600, up / 60 % 60, up % 60), "od uruchomienia jądra", ctx);
        stat_card(c, Rect::new(area.x + pad + cw + 12, row1, cw, 84), "PROCESY", &format!("{}", i.procs), "jądro + vgpu + loom", ctx);
        stat_card(c, Rect::new(area.x + pad + 2 * (cw + 12), row1, cw, 84), "OKNA", &format!("{}", ctx.stats.windows), "zarządzane przez loom", ctx);
        stat_card(c, Rect::new(area.x + pad, row2, cw, 84), "DYSK", &disk, &format!("{} · {}", ctx.storage.fs_name(), human_size(ctx.storage.bytes)), ctx);
        stat_card(c, Rect::new(area.x + pad + cw + 12, row2, cw, 84), "EKRAN", &format!("{}×{}", ctx.stats.width, ctx.stats.height), "vgpu · framebuffer 32 bpp", ctx);
        stat_card(c, Rect::new(area.x + pad + 2 * (cw + 12), row2, cw, 84), "KLATKA", &frame_ms, "ostatnia kompozycja", ctx);
    }
}
