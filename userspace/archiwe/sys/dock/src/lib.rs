//! The dock of the desktop: application tiles, pinned and running apps.

#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use sys_theme::Theme;
use sys_widgets::icons::{Icon, draw_icon};
pub use sys_widgets::app::{App, app_tile, app_tile_of};
use sys_widgets::{BoxStyle, Input, Tween, Ui, UiState};
use vise::{Canvas, Color, Rect};
use wire::WindowInfo;

const MAGNIFY_REACH: f32 = 2.6;
const ANIM_MS: u64 = 160;
const HOVER_DELAY_MS: u64 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Edge {
    #[default]
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub fn parse(s: &str) -> Option<Edge> {
        Some(match s {
            "bottom" => Edge::Bottom,
            "left" => Edge::Left,
            "right" => Edge::Right,
            _ => return None,
        })
    }

    fn vertical(self) -> bool {
        self != Edge::Bottom
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub app: Option<App>,
    pub owner: Option<u64>,
    pub title: String,
    pub windows: Vec<u64>,
    pub focused: Option<u64>,
    pub pinned: bool,
}

impl Item {
    pub fn label(&self) -> &str {
        match &self.app {
            Some(a) => &a.name,
            None => &self.title,
        }
    }

}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Launch(App),
    Focus(u64),
    Minimize(u64),
    Close(u64),
    Menu { item: usize, anchor: Rect },
    Launcher,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub edge: Edge,
    pub tile: i32,
    pub magnify: i32,
    pub margin: i32,
    pub autohide: bool,
    pub launcher: bool,
    pub plate: Option<BoxStyle>,
    pub indicator: Option<Color>,
}

impl Default for Config {
    fn default() -> Self {
        Config { edge: Edge::Bottom, tile: 48, magnify: 22, margin: 10, autohide: false, launcher: true, plate: None, indicator: None }
    }
}

pub struct Dock {
    pub config: Config,
    pub screen: Rect,
    pinned: Vec<App>,
    items: Vec<Item>,
    ui: UiState,
    hover: Option<usize>,
    hover_since: u64,
    pointer: Option<(i32, i32)>,
    reveal: Tween,
    zoom: Tween,
}

impl Dock {
    pub fn new(screen: Rect, config: Config) -> Dock {
        let shown = if config.autohide { 0 } else { 1024 };
        Dock {
            config,
            screen,
            pinned: Vec::new(),
            items: Vec::new(),
            ui: UiState::default(),
            hover: None,
            hover_since: 0,
            pointer: None,
            reveal: Tween::new(shown),
            zoom: Tween::new(0),
        }
    }

    pub fn set_pinned(&mut self, apps: Vec<App>) {
        self.pinned = apps;
        let windows: Vec<(WindowInfo, String)> = Vec::new();
        self.sync(&windows, &[], |_| None);
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// `icons`: images windows chose for themselves (window id, path); they
    /// stand in for apps the launcher did not start, or that have no image.
    pub fn sync(&mut self, windows: &[(WindowInfo, String)], icons: &[(u64, String)], app_of: impl Fn(u64) -> Option<App>) {
        let mut items: Vec<Item> = self
            .pinned
            .iter()
            .map(|a| Item { app: Some(a.clone()), owner: None, title: a.name.clone(), windows: Vec::new(), focused: None, pinned: true })
            .collect();
        let pinned = items.len();
        for (info, title) in windows {
            let icon = icons.iter().find(|(id, _)| *id == info.id).map(|(_, p)| p.clone());
            let app = match (app_of(info.owner), icon) {
                (Some(mut a), Some(path)) if a.image.is_none() => {
                    a.image = Some(path);
                    Some(a)
                }
                (None, Some(path)) => {
                    let mut a = App::new(&alloc::format!("okno-{}", info.owner), title, "", Icon::Window, Color::hex(0x5B5F7A));
                    a.image = Some(path);
                    Some(a)
                }
                (app, _) => app,
            };
            let slot = match &app {
                Some(app) => items.iter().position(|i| i.app.as_ref().is_some_and(|a| a.id == app.id)),
                None => items[pinned..].iter().position(|i| i.owner == Some(info.owner)).map(|p| p + pinned),
            };
            let index = match slot {
                Some(i) => i,
                None => {
                    items.push(Item { app, owner: Some(info.owner), title: title.clone(), windows: Vec::new(), focused: None, pinned: false });
                    items.len() - 1
                }
            };
            let item = &mut items[index];
            item.windows.push(info.id);
            if info.focused {
                item.focused = Some(info.id);
            }
            if item.app.is_none() || item.title.is_empty() {
                item.title = title.clone();
            }
        }
        self.items = items;
        self.hover = self.hover.filter(|&h| h < self.slots());
    }

    fn slots(&self) -> usize {
        self.items.len() + self.config.launcher as usize
    }

    fn base_length(&self) -> i32 {
        let gap = self.config.tile / 4;
        self.slots() as i32 * (self.config.tile + gap) + gap
    }

    fn thickness(&self) -> i32 {
        self.config.tile + self.config.tile / 2
    }

    pub fn reserved(&self) -> Rect {
        if self.config.autohide {
            return Rect::default();
        }
        let t = self.thickness() + self.config.margin;
        let s = self.screen;
        match self.config.edge {
            Edge::Bottom => Rect::new(s.x, s.bottom() - t, s.w, t),
            Edge::Left => Rect::new(s.x, s.y, t, s.h),
            Edge::Right => Rect::new(s.right() - t, s.y, t, s.h),
        }
    }

    fn shift(&self, now: u64) -> i32 {
        let hidden = self.thickness() + self.config.margin + 4;
        hidden - hidden * self.reveal.value(now) / 1024
    }

    fn plate(&self, now: u64) -> Rect {
        let (len, thick, m) = (self.base_length(), self.thickness(), self.config.margin);
        let s = self.screen;
        let off = self.shift(now);
        match self.config.edge {
            Edge::Bottom => Rect::new(s.x + (s.w - len) / 2, s.bottom() - m - thick + off, len, thick),
            Edge::Left => Rect::new(s.x + m - off, s.y + (s.h - len) / 2, thick, len),
            Edge::Right => Rect::new(s.right() - m - thick + off, s.y + (s.h - len) / 2, thick, len),
        }
    }

    pub fn bounds(&self, now: u64) -> Rect {
        let extra = self.config.magnify + self.config.tile / 2 + 48;
        let p = self.plate(now);
        let grow = self.config.magnify * 2 + self.config.tile;
        match self.config.edge {
            Edge::Bottom => Rect::new(p.x - grow, p.y - extra, p.w + grow * 2, p.h + extra),
            Edge::Left => Rect::new(p.x, p.y - grow, p.w + extra + 160, p.h + grow * 2),
            Edge::Right => Rect::new(p.x - extra - 160, p.y - grow, p.w + extra + 160, p.h + grow * 2),
        }
    }

    fn scale(&self, center: i32, now: u64) -> i32 {
        let Some((px, py)) = self.pointer else { return 0 };
        let along = if self.config.edge.vertical() { py } else { px };
        let reach = self.config.tile as f32 * MAGNIFY_REACH;
        let d = (along - center) as f32 / reach;
        if d.abs() >= 1.0 {
            return 0;
        }
        let falloff = (libm::cosf(d * core::f32::consts::PI) + 1.0) / 2.0;
        (falloff * self.config.magnify as f32 * self.zoom.value(now) as f32 / 1024.0) as i32
    }

    pub fn tiles(&self, now: u64) -> Vec<Rect> {
        let plate = self.plate(now);
        let tile = self.config.tile;
        let gap = tile / 4;
        let vertical = self.config.edge.vertical();
        let base = if vertical { plate.y } else { plate.x } + gap;
        let sizes: Vec<i32> = (0..self.slots() as i32).map(|i| tile + self.scale(base + i * (tile + gap) + tile / 2, now)).collect();
        let total: i32 = sizes.iter().sum::<i32>() + gap * (sizes.len() as i32 - 1).max(0);
        let middle = if vertical { plate.y + plate.h / 2 } else { plate.x + plate.w / 2 };
        let mut at = middle - total / 2;
        sizes
            .iter()
            .map(|&size| {
                let r = match self.config.edge {
                    Edge::Bottom => Rect::new(at, plate.bottom() - tile / 4 - size, size, size),
                    Edge::Left => Rect::new(plate.x + tile / 4, at, size, size),
                    Edge::Right => Rect::new(plate.right() - tile / 4 - size, at, size, size),
                };
                at += size + gap;
                r
            })
            .collect()
    }

    fn backplate(&self, tiles: &[Rect], now: u64) -> Rect {
        let plate = self.plate(now);
        let gap = self.config.tile / 4;
        let (Some(first), Some(last)) = (tiles.first(), tiles.last()) else { return plate };
        match self.config.edge {
            Edge::Bottom => Rect::new(first.x - gap, plate.y, last.right() + gap - (first.x - gap), plate.h),
            _ => Rect::new(plate.x, first.y - gap, plate.w, last.bottom() + gap - (first.y - gap)),
        }
    }

    fn trigger(&self) -> Rect {
        let s = self.screen;
        match self.config.edge {
            Edge::Bottom => Rect::new(s.x, s.bottom() - 2, s.w, 2),
            Edge::Left => Rect::new(s.x, s.y, 2, s.h),
            Edge::Right => Rect::new(s.right() - 2, s.y, 2, s.h),
        }
    }

    pub fn contains(&self, x: i32, y: i32, now: u64) -> bool {
        let tiles = self.tiles(now);
        self.backplate(&tiles, now).outset(4).contains(x, y) || tiles.iter().any(|t| t.contains(x, y))
    }

    pub fn animating(&self, now: u64) -> bool {
        self.reveal.running(now) || self.zoom.running(now) || (self.hover.is_some() && now < self.hover_since + HOVER_DELAY_MS + 20)
    }

    pub fn next_wake(&self, now: u64) -> Option<u64> {
        if self.animating(now) { Some(now + 16) } else { None }
    }

    pub fn handle(&mut self, input: &Input, now: u64) -> Option<Action> {
        let (x, y) = (input.x, input.y);
        let over = input.inside && self.contains(x, y, now);
        self.pointer = over.then_some((x, y));
        self.zoom.set(if over { 1024 } else { 0 }, now, ANIM_MS);
        if self.config.autohide {
            let show = over || (input.inside && self.trigger().contains(x, y));
            self.reveal.set(if show { 1024 } else { 0 }, now, ANIM_MS * 2);
        }
        let tiles = self.tiles(now);
        let hover = if over { tiles.iter().position(|t| t.contains(x, y)) } else { None };
        if hover != self.hover {
            self.hover = hover;
            self.hover_since = now;
        }
        let index = hover?;
        if index == self.items.len() {
            return input.released.then_some(Action::Launcher);
        }
        let item = &self.items[index];
        if input.pressed && input.button == 1 {
            return Some(Action::Menu { item: index, anchor: tiles[index] });
        }
        if !input.released || input.button == 1 {
            return None;
        }
        if input.button == 2 {
            return item.windows.first().map(|&w| Action::Close(w));
        }
        Some(match (item.windows.as_slice(), &item.app) {
            ([], Some(app)) => Action::Launch(app.clone()),
            ([], None) => return None,
            (windows, _) => match item.focused.and_then(|f| windows.iter().position(|&w| w == f)) {
                Some(i) if windows.len() == 1 => Action::Minimize(windows[i]),
                Some(i) => Action::Focus(windows[(i + 1) % windows.len()]),
                None => Action::Focus(windows[0]),
            },
        })
    }

    pub fn draw(&mut self, c: &mut Canvas, theme: &Theme, now: u64) {
        let tiles = self.tiles(now);
        let plate = self.backplate(&tiles, now);
        let input = Input::default();
        let mut ui = Ui::new(c, theme, &input, &mut self.ui);
        match &self.config.plate {
            Some(style) => style.draw(ui.canvas, plate),
            None => ui.glass(plate, theme.metrics.radius + 4),
        }
        let p = theme.palette;
        let fallback = p.accent;
        for (i, item) in self.items.iter().enumerate() {
            let r = tiles[i];
            app_tile_of(ui.canvas, r, item.app.as_ref(), fallback);
            let dots = item.windows.len().min(3) as i32;
            for d in 0..dots {
                let (dx, dy) = match self.config.edge {
                    Edge::Bottom => (r.x + r.w / 2 + (d * 2 - dots + 1) * 5, plate.bottom() - 5),
                    Edge::Left => (plate.x + 5, r.y + r.h / 2 + (d * 2 - dots + 1) * 5),
                    Edge::Right => (plate.right() - 5, r.y + r.h / 2 + (d * 2 - dots + 1) * 5),
                };
                let active = self.config.indicator.unwrap_or(p.accent.lighten(60));
                let color = if item.focused.is_some() { active } else { p.text_dim };
                ui.canvas.fill_circle(dx, dy, 2, color);
            }
        }
        if self.config.launcher {
            let r = tiles[self.items.len()];
            ui.canvas.fill_rounded(r, r.w * 23 / 100, p.hover);
            ui.canvas.stroke_rounded(r, r.w * 23 / 100, 1, p.border);
            let s = r.w / 2;
            draw_icon(ui.canvas, Icon::Apps, r.centered(s, s), p.text);
        }
        if let Some(h) = self.hover.filter(|_| now >= self.hover_since + HOVER_DELAY_MS) {
            let label = if h == self.items.len() { rt::i18n::tr("Aplikacje") } else { self.items[h].label() };
            let anchor = tiles[h];
            let (w, h) = ui.bubble_size(label);
            let cy = anchor.y + (anchor.h - h) / 2;
            match self.config.edge {
                Edge::Bottom => ui.tooltip(anchor, label, true),
                Edge::Left => ui.bubble(anchor.right() + 12, cy, label),
                Edge::Right => ui.bubble(anchor.x - 12 - w, cy, label),
            }
        }
        ui.finish();
    }
}
