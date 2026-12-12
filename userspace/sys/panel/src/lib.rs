#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::time::DateTime;
use sys_theme::Theme;
use sys_widgets::icons::{Icon, draw_icon};
use sys_widgets::{Input, Row, Tween, Ui, UiState, child, id};
use vise::text::{Align, Weight};
use vise::{Canvas, Rect};

const DAYS: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const MONTHS: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];

pub fn clock_text(d: &DateTime, seconds: bool) -> String {
    if seconds { format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second) } else { format!("{:02}:{:02}", d.hour, d.minute) }
}

pub fn date_text(d: &DateTime) -> String {
    let day = DAYS.get(d.weekday as usize % 7).copied().unwrap_or("");
    let month = MONTHS.get((d.month as usize).saturating_sub(1)).copied().unwrap_or("");
    format!("{day}, {} {month} {}", d.day, d.year)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tray {
    pub id: u64,
    pub icon: Icon,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub workspace: usize,
    pub workspaces: usize,
    pub occupied: u32,
    pub title: String,
    pub time: Option<DateTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Launcher(Rect),
    Workspace(usize),
    Clock(Rect),
    Tray { id: u64, anchor: Rect },
}

pub struct Panel {
    pub height: i32,
    pub screen: Rect,
    pub seconds: bool,
    pub tray: Vec<Tray>,
    ui: UiState,
}

struct Parts {
    launcher: Rect,
    workspaces: Vec<Rect>,
    title: Rect,
    clock: Rect,
    tray: Vec<Rect>,
}

impl Panel {
    pub fn new(screen: Rect, height: i32) -> Panel {
        Panel { height, screen, seconds: false, tray: Vec::new(), ui: UiState::default() }
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.screen.x, self.screen.y, self.screen.w, self.height)
    }

    fn parts(&self, status: &Status) -> Parts {
        let bar = self.rect().inset(4);
        let mut row = Row::new(bar, 4);
        let launcher = row.next(bar.h + 8);
        let workspaces = (0..status.workspaces.max(1)).map(|_| row.next(bar.h)).collect();
        let tray_w = bar.h + 6;
        let mut tray: Vec<Rect> = self.tray.iter().map(|t| row.from_right(if t.label.is_some() { tray_w + 52 } else { tray_w })).collect();
        tray.reverse();
        let rest = row.rest();
        let clock_w = 200;
        let clock = Rect::new(bar.x + (bar.w - clock_w) / 2, bar.y, clock_w, bar.h);
        let title = Rect::new(rest.x + 8, bar.y, (clock.x - rest.x - 16).max(0), bar.h);
        Parts { launcher, workspaces, title, clock, tray }
    }

    pub fn handle(&mut self, input: &Input, status: &Status) -> Option<Action> {
        if !input.released || !input.inside || !self.rect().contains(input.x, input.y) {
            return None;
        }
        let parts = self.parts(status);
        let (x, y) = (input.x, input.y);
        if parts.launcher.contains(x, y) {
            return Some(Action::Launcher(parts.launcher));
        }
        if let Some(i) = parts.workspaces.iter().position(|r| r.contains(x, y)) {
            return Some(Action::Workspace(i));
        }
        if parts.clock.contains(x, y) {
            return Some(Action::Clock(parts.clock));
        }
        parts.tray.iter().zip(self.tray.iter()).find(|(r, _)| r.contains(x, y)).map(|(r, t)| Action::Tray { id: t.id, anchor: *r })
    }

    pub fn draw(&mut self, c: &mut Canvas, theme: &Theme, input: &Input, status: &Status) {
        let parts = self.parts(status);
        let bar = self.rect();
        let mut ui = Ui::new(c, theme, input, &mut self.ui);
        ui.canvas.clear(bar);
        let p = theme.palette;
        ui.canvas.fill_rect(bar, vise::Paint::Glass(p.glass));
        ui.canvas.fill_rect(Rect::new(bar.x, bar.bottom() - 1, bar.w, 1), p.border);
        ui.icon_button(id("panel.launcher"), parts.launcher, Icon::Apps);
        for (i, r) in parts.workspaces.iter().enumerate() {
            let resp = ui.interact(child(id("panel.workspace"), i), *r);
            let current = i == status.workspace;
            let busy = status.occupied & (1 << i) != 0;
            let dot = r.centered(if current { 22 } else { 8 }, 8);
            let color = if current {
                p.accent
            } else if busy {
                p.text_dim
            } else {
                p.border
            };
            if resp.hovered {
                ui.hand();
                ui.canvas.fill_rounded(*r, theme.metrics.radius_small, p.hover);
            }
            ui.canvas.fill_rounded(dot, 4, color);
        }
        let font = theme.metrics.font;
        ui.text(parts.title, &status.title, font, Weight::Medium, p.text, Align::Left);
        if let Some(t) = &status.time {
            let text = format!("{}  {}", short_date(t), clock_text(t, self.seconds));
            let r = ui.interact(id("panel.clock"), parts.clock);
            if r.hovered {
                ui.canvas.fill_rounded(parts.clock, theme.metrics.radius_small, p.hover);
            }
            ui.text(parts.clock, &text, font, Weight::Medium, p.text, Align::Center);
        }
        for (i, (r, t)) in parts.tray.iter().zip(self.tray.iter()).enumerate() {
            let resp = ui.interact(child(id("panel.tray"), i), *r);
            if resp.hovered {
                ui.hand();
                ui.canvas.fill_rounded(*r, theme.metrics.radius_small, p.hover);
            }
            let icon_box = Rect::new(r.x + 3, r.y, r.h, r.h).centered(r.h * 3 / 5, r.h * 3 / 5);
            draw_icon(ui.canvas, t.icon, icon_box, p.text);
            if let Some(label) = &t.label {
                let lr = Rect::new(r.x + r.h + 2, r.y, r.w - r.h - 4, r.h);
                ui.text(lr, label, theme.metrics.font_small, Weight::Medium, p.text, Align::Left);
            }
        }
        ui.finish();
    }

    pub fn cursor(&self) -> u64 {
        self.ui.cursor()
    }
}

fn short_date(d: &DateTime) -> String {
    let day = DAYS.get(d.weekday as usize % 7).map_or("", |s| &s[..s.char_indices().nth(3).map_or(s.len(), |(i, _)| i)]);
    format!("{day} {} {}", d.day, MONTHS.get((d.month as usize).saturating_sub(1)).map_or("", |m| &m[..m.char_indices().nth(3).map_or(m.len(), |(i, _)| i)]))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub title: String,
    pub body: String,
    pub icon: Icon,
    pub until: u64,
}

pub struct Toasts {
    pub list: Vec<Toast>,
    pub width: i32,
    fade: Tween,
}

impl Default for Toasts {
    fn default() -> Self {
        Toasts { list: Vec::new(), width: 340, fade: Tween::new(0) }
    }
}

impl Toasts {
    pub fn push(&mut self, title: &str, body: &str, icon: Icon, now: u64, duration_ms: u64) {
        self.list.push(Toast { title: title.into(), body: body.into(), icon, until: now + duration_ms });
        self.fade.set(1024, now, 200);
    }

    pub fn expire(&mut self, now: u64) -> bool {
        let before = self.list.len();
        self.list.retain(|t| t.until > now);
        before != self.list.len()
    }

    pub fn next_wake(&self, now: u64) -> Option<u64> {
        let fading = self.fade.running(now).then_some(now + 16);
        let expiry = self.list.iter().map(|t| t.until).min();
        fading.into_iter().chain(expiry).min()
    }

    pub fn area(&self, screen: Rect, top: i32) -> Rect {
        Rect::new(screen.right() - self.width - 12, top + 12, self.width, self.list.len() as i32 * 82)
    }

    pub fn draw(&self, c: &mut Canvas, theme: &Theme, screen: Rect, top: i32) {
        let input = Input::default();
        let mut state = UiState::default();
        let mut ui = Ui::new(c, theme, &input, &mut state);
        let p = theme.palette;
        let area = self.area(screen, top);
        for (i, t) in self.list.iter().enumerate() {
            let r = Rect::new(area.x, area.y + i as i32 * 82, area.w, 72);
            ui.glass(r, theme.metrics.radius);
            draw_icon(ui.canvas, t.icon, Rect::new(r.x + 16, r.y + 20, 32, 32), p.accent.lighten(30));
            let text = Rect::new(r.x + 60, r.y + 14, r.w - 76, 22);
            ui.text(text, &t.title, theme.metrics.font, Weight::Bold, p.text, Align::Left);
            ui.text(text.offset(0, 24), &t.body, theme.metrics.font_small, Weight::Regular, p.text_dim, Align::Left);
        }
        ui.finish();
    }
}

