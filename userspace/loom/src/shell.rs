use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::time::DateTime;
use vise::global::Global;
use vise::{Canvas, Color, Mask, Path, Rect, Weight, vise};

use crate::apps::{AppKind, Power};
use crate::axolotl;
use crate::icons::{self, Glyph};
use crate::theme::Theme;
use crate::ui::TextField;
use crate::wm::WORKSPACES;

pub const PANEL_H: i32 = 30;
pub const DOCK_W: i32 = 66;
pub const DOCK_TILE: i32 = 44;
pub const DOCK_GAP: i32 = 10;
pub const DOCK_MARGIN: i32 = 10;

const DAYS: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];
const MONTHS: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
const DAYS_LONG: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const MONTHS_LONG: [&str; 12] = [
    "stycznia",
    "lutego",
    "marca",
    "kwietnia",
    "maja",
    "czerwca",
    "lipca",
    "sierpnia",
    "września",
    "października",
    "listopada",
    "grudnia",
];

pub fn clock_label(d: &DateTime, seconds: bool, date: bool) -> String {
    let mut s = if date { format!("{} {} {} ", DAYS[d.weekday as usize % 7], d.day, MONTHS[(d.month as usize + 11) % 12]) } else { String::new() };
    s.push_str(&format!("{:02}:{:02}", d.hour, d.minute));
    if seconds {
        s.push_str(&format!(":{:02}", d.second));
    }
    s
}

pub fn long_date(d: &DateTime) -> String {
    format!("{}, {} {}", DAYS_LONG[d.weekday as usize % 7], d.day, MONTHS_LONG[(d.month as usize + 11) % 12])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockItem {
    App(AppKind),
    Launcher,
    Lock,
}

impl DockItem {
    pub fn label(&self) -> &'static str {
        match self {
            DockItem::App(k) => k.name(),
            DockItem::Launcher => "Aplikacje",
            DockItem::Lock => "Zablokuj ekran",
        }
    }
}

pub struct Dock {
    pub rect: Rect,
    pub items: Vec<(DockItem, Rect)>,
}

impl Dock {
    pub fn layout(screen: Rect, apps: &[AppKind], tile: i32) -> Dock {
        let avail = screen.h - PANEL_H - 2 * DOCK_MARGIN;
        let n = apps.len() as i32;
        let fit = (avail - 3 * DOCK_GAP - 1) / (n + 2).max(1) - DOCK_GAP;
        let tile = tile.min(fit).max(24);
        let width = tile + DOCK_W - DOCK_TILE;
        let h = DOCK_GAP + n * (tile + DOCK_GAP) + 1 + DOCK_GAP + 2 * (tile + DOCK_GAP);
        let rect = Rect::new(screen.right() - width - DOCK_MARGIN, PANEL_H + (screen.h - PANEL_H - h) / 2, width, h);
        let x = rect.x + (width - tile) / 2;
        let mut y = rect.y + DOCK_GAP;
        let mut items = Vec::new();
        for &k in apps {
            items.push((DockItem::App(k), Rect::new(x, y, tile, tile)));
            y += tile + DOCK_GAP;
        }
        y += DOCK_GAP + 1;
        items.push((DockItem::Launcher, Rect::new(x, y, tile, tile)));
        y += tile + DOCK_GAP;
        items.push((DockItem::Lock, Rect::new(x, y, tile, tile)));
        Dock { rect, items }
    }

    pub fn item_at(&self, x: i32, y: i32) -> Option<(DockItem, Rect)> {
        self.items.iter().copied().find(|(_, r)| r.outset(DOCK_GAP / 2).contains(x, y))
    }

    pub fn separator_y(&self) -> i32 {
        self.items.iter().find(|i| i.0 == DockItem::Launcher).map(|i| i.1.y - DOCK_GAP).unwrap_or(self.rect.y)
    }

    pub fn tooltip_rect(&self, item: &Rect, label: &str) -> Rect {
        let w = vise::text::measure(label, 13, Weight::Medium) + 24;
        Rect::new(self.rect.x - w - 12, item.y + (item.h - 28) / 2, w, 28)
    }

    pub fn draw(&self, c: &mut Canvas, t: &Theme, running: &[(AppKind, bool)], hover: Option<DockItem>, launcher: bool) {
        let p = t.palette;
        let r = self.rect;
        let sep = self.separator_y();
        vise! { c =>
            shadow(r) { radius: 20; blur: 22; color: p.shadow.with_alpha(140); offset: 0, 8; }
            glass(r) { radius: 20; tint: t.dock_glass(); border: 1, p.border; }
            rect(Rect::new(r.x + 14, sep, r.w - 28, 1)) { fill: p.border; }
        }
        for &(item, rect) in &self.items {
            let hovered = hover == Some(item);
            let lift = if hovered { 2 } else { 0 };
            let tile = Rect::new(rect.x - lift, rect.y - lift, rect.w + 2 * lift, rect.h + 2 * lift);
            match item {
                DockItem::App(kind) => {
                    icons::app_tile(c, tile, kind, t);
                    if let Some(&(_, focused)) = running.iter().find(|r| r.0 == kind) {
                        let h = if focused { 14 } else { 6 };
                        vise! { c =>
                            rect(Rect::new(r.x + 4, rect.y + (rect.h - h) / 2, 4, h)) { radius: 2; fill: if focused { t.accent.lighten(40) } else { p.text_dim }; }
                        }
                    }
                }
                DockItem::Launcher | DockItem::Lock => {
                    let active = item == DockItem::Launcher && launcher;
                    let bg = if active { t.accent_soft() } else if hovered { p.surface_hover } else { p.surface };
                    let glyph = if item == DockItem::Launcher { Glyph::Grid } else { Glyph::Lock };
                    vise! { c =>
                        rect(tile) { radius: 12; fill: bg; border: 1, p.border.fade(160); }
                    }
                    let g = tile.w / 2;
                    icons::draw_glyph(c, glyph, tile.centered(g, g), if active { t.accent.lighten(50) } else { p.text_dim });
                }
            }
        }
    }

    pub fn draw_tooltip(&self, c: &mut Canvas, t: &Theme, item: DockItem) {
        let Some(&(_, rect)) = self.items.iter().find(|i| i.0 == item) else {
            return;
        };
        let label = item.label();
        let tip = self.tooltip_rect(&rect, label);
        let p = t.palette;
        vise! { c =>
            shadow(tip) { radius: 10; blur: 12; color: p.shadow.with_alpha(110); offset: 0, 4; }
            glass(tip) { radius: 10; tint: t.panel_glass(); border: 1, p.border; }
            text(label) { inside: tip; align: center; size: 13; weight: medium; color: p.text; }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelHit {
    Logo,
    Menu(usize),
    Workspace(usize),
    Tiling,
    Clock,
}

pub struct PanelState<'a> {
    pub app: &'a str,
    pub menus: &'a [&'static str],
    pub workspace: usize,
    pub occupied: [bool; WORKSPACES],
    pub tiling: bool,
    pub clock: &'a str,
    pub open_menu: Option<PanelHit>,
    pub layout: &'a str,
}

pub struct Panel {
    pub logo: Rect,
    pub app: Rect,
    pub menus: Vec<Rect>,
    pub workspaces: [Rect; WORKSPACES],
    pub tiling: Rect,
    pub layout: Rect,
    pub clock: Rect,
}

impl Panel {
    pub fn layout(screen: Rect, st: &PanelState) -> Panel {
        let logo = Rect::new(10, 3, 34, PANEL_H - 6);
        let app_w = vise::text::measure(st.app, 13, Weight::Bold) + 20;
        let app = Rect::new(logo.right() + 2, 0, app_w, PANEL_H);
        let mut x = app.right();
        let menus = st
            .menus
            .iter()
            .map(|m| {
                let w = vise::text::measure(m, 13, Weight::Regular) + 20;
                let r = Rect::new(x, 0, w, PANEL_H);
                x += w;
                r
            })
            .collect();
        let clock_w = vise::text::measure(st.clock, 13, Weight::Medium) + 20;
        let clock = Rect::new(screen.right() - clock_w - 8, 0, clock_w, PANEL_H);
        let layout = Rect::new(clock.x - 40, 0, 36, PANEL_H);
        let tiling = Rect::new(layout.x - 34, 0, 30, PANEL_H);
        let mut workspaces = [Rect::default(); WORKSPACES];
        let mut wx = tiling.x - 10;
        for i in (0..WORKSPACES).rev() {
            let w = if i == st.workspace { 26 } else { 14 };
            wx -= w;
            workspaces[i] = Rect::new(wx, 0, w, PANEL_H);
            wx -= 2;
        }
        Panel { logo, app, menus, workspaces, tiling, layout, clock }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<PanelHit> {
        if y >= PANEL_H {
            return None;
        }
        if self.logo.contains(x, y) {
            return Some(PanelHit::Logo);
        }
        if let Some(i) = self.menus.iter().position(|r| r.contains(x, y)) {
            return Some(PanelHit::Menu(i));
        }
        if let Some(i) = self.workspaces.iter().position(|r| r.contains(x, y)) {
            return Some(PanelHit::Workspace(i));
        }
        if self.tiling.contains(x, y) {
            return Some(PanelHit::Tiling);
        }
        if self.clock.contains(x, y) {
            return Some(PanelHit::Clock);
        }
        None
    }

    pub fn anchor(&self, hit: PanelHit) -> Rect {
        match hit {
            PanelHit::Logo => self.logo,
            PanelHit::Menu(i) => self.menus.get(i).copied().unwrap_or(self.app),
            PanelHit::Workspace(i) => self.workspaces[i],
            PanelHit::Tiling => self.tiling,
            PanelHit::Clock => self.clock,
        }
    }

    pub fn draw(&self, c: &mut Canvas, t: &Theme, st: &PanelState, hover: Option<PanelHit>) {
        let p = t.palette;
        let bar = Rect::new(0, 0, c.bounds().w, PANEL_H);
        let highlight = |h: PanelHit| st.open_menu == Some(h) || hover == Some(h);
        vise! { c =>
            glass(bar) { tint: t.panel_glass(); }
            rect(Rect::new(0, PANEL_H - 1, bar.w, 1)) { fill: p.border.fade(180); }
            if highlight(PanelHit::Logo) {
                rect(self.logo) { radius: 7; fill: p.surface_hover; }
            }
        }
        let lw = 30;
        axolotl::draw(c, self.logo.x + 2, (PANEL_H - axolotl::height_for(lw)) / 2, lw, Some(t.accent));
        vise! { c =>
            text(st.app) { inside: self.app; align: center; size: 13; weight: bold; color: p.text; }
        }
        for (i, (name, r)) in st.menus.iter().zip(self.menus.iter()).enumerate() {
            let on = highlight(PanelHit::Menu(i));
            vise! { c =>
                if on {
                    rect(r.inset(3)) { radius: 6; fill: p.surface_hover; }
                }
                text(name) { inside: *r; align: center; size: 13; color: if on { p.text } else { p.text_dim }; }
            }
        }
        for (i, r) in self.workspaces.iter().enumerate() {
            let current = i == st.workspace;
            let pill = Rect::new(r.x + 2, PANEL_H / 2 - 4, r.w - 4, 8);
            let color = if current {
                t.accent.lighten(30)
            } else if st.occupied[i] {
                p.text_dim
            } else {
                p.text_faint.fade(150)
            };
            vise! { c =>
                rect(pill) { radius: 4; fill: color; }
            }
        }
        let tiling_bg = if st.tiling { t.accent_soft() } else if hover == Some(PanelHit::Tiling) { p.surface_hover } else { Color::TRANSPARENT };
        vise! { c =>
            rect(self.tiling.inset(4)) { radius: 6; fill: tiling_bg; }
        }
        icons::draw_glyph(c, Glyph::Tiles, self.tiling.centered(16, 16), if st.tiling { t.accent.lighten(60) } else { p.text_dim });
        vise! { c =>
            rect(self.layout.inset(6)) { radius: 5; border: 1, p.text_faint.fade(160); }
            text(st.layout) { inside: self.layout; align: center; size: 11; weight: bold; color: p.text_dim; }
            text(st.clock) { inside: self.clock; align: center; size: 13; weight: medium; color: p.text; }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuCmd {
    Open(AppKind),
    NewWindow,
    Close,
    Minimize,
    Maximize,
    ToggleFloating,
    ToggleTiling,
    Orientation,
    NextTheme,
    Workspace(usize),
    SendTo(usize),
    Launcher,
    Lock,
    Power(Power),
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub hint: &'static str,
    pub cmd: Option<MenuCmd>,
    pub checked: Option<bool>,
}

impl MenuItem {
    fn new(label: &str, hint: &'static str, cmd: MenuCmd) -> Self {
        MenuItem { label: label.into(), hint, cmd: Some(cmd), checked: None }
    }

    fn check(label: &str, hint: &'static str, cmd: MenuCmd, on: bool) -> Self {
        MenuItem { label: label.into(), hint, cmd: Some(cmd), checked: Some(on) }
    }

    fn separator() -> Self {
        MenuItem { label: String::new(), hint: "", cmd: None, checked: None }
    }

    fn disabled(label: &str, hint: &'static str) -> Self {
        MenuItem { label: label.into(), hint, cmd: None, checked: None }
    }

    pub fn is_separator(&self) -> bool {
        self.label.is_empty()
    }
}

pub struct MenuCtx {
    pub app: Option<AppKind>,
    pub has_window: bool,
    pub tiling: bool,
    pub floating: bool,
    pub workspace: usize,
}

pub fn menu_items(hit: PanelHit, name: &str, m: &MenuCtx) -> Vec<MenuItem> {
    let mut v = Vec::new();
    match (hit, name) {
        (PanelHit::Logo, _) => {
            v.push(MenuItem::new("O systemie Kosix OS", "", MenuCmd::Open(AppKind::About)));
            v.push(MenuItem::new("Ustawienia systemu…", "", MenuCmd::Open(AppKind::Settings)));
            v.push(MenuItem::new("Monitor systemu", "", MenuCmd::Open(AppKind::Monitor)));
            v.push(MenuItem::separator());
            v.push(MenuItem::new("Aplikacje", "Super Spacja", MenuCmd::Launcher));
            v.push(MenuItem::new("Zablokuj ekran", "Super L", MenuCmd::Lock));
            v.push(MenuItem::separator());
            v.push(MenuItem::new("Uruchom ponownie…", "", MenuCmd::Power(Power::Reboot)));
            v.push(MenuItem::new("Wyłącz…", "", MenuCmd::Power(Power::Off)));
        }
        (_, "Plik") => {
            if m.app.is_some() {
                v.push(MenuItem::new("Nowe okno", "", MenuCmd::NewWindow));
            }
            v.push(MenuItem::new("Nowy terminal", "Super Enter", MenuCmd::Open(AppKind::Terminal)));
            v.push(MenuItem::new("Nowa notatka", "Super N", MenuCmd::Open(AppKind::Notes)));
            v.push(MenuItem::new("Pliki", "Super E", MenuCmd::Open(AppKind::Files)));
            v.push(MenuItem::separator());
            if m.has_window {
                v.push(MenuItem::new("Zamknij okno", "Super Q", MenuCmd::Close));
            } else {
                v.push(MenuItem::disabled("Zamknij okno", "Super Q"));
            }
        }
        (_, "Edycja") => {
            v.push(MenuItem::disabled("Cofnij", "Ctrl Z"));
            v.push(MenuItem::disabled("Kopiuj", "Ctrl C"));
            v.push(MenuItem::disabled("Wklej", "Ctrl V"));
            v.push(MenuItem::separator());
            v.push(MenuItem::new("Ustawienia…", "", MenuCmd::Open(AppKind::Settings)));
        }
        (_, "Widok") => {
            v.push(MenuItem::check("Kafelkowanie", "Super Y", MenuCmd::ToggleTiling, m.tiling));
            if m.has_window {
                v.push(MenuItem::check("Okno pływające", "Super G", MenuCmd::ToggleFloating, m.floating));
                v.push(MenuItem::new("Zmień kierunek podziału", "Super O", MenuCmd::Orientation));
            }
            v.push(MenuItem::separator());
            v.push(MenuItem::new("Następny motyw", "Super T", MenuCmd::NextTheme));
        }
        (_, "Przejdź") => {
            for i in 0..WORKSPACES {
                v.push(MenuItem::check(&format!("Obszar roboczy {}", i + 1), ["Super 1", "Super 2", "Super 3", "Super 4"][i], MenuCmd::Workspace(i), m.workspace == i));
            }
        }
        (_, "Okno") => {
            if m.has_window {
                v.push(MenuItem::new("Minimalizuj", "", MenuCmd::Minimize));
                v.push(MenuItem::new("Maksymalizuj", "Super M", MenuCmd::Maximize));
                v.push(MenuItem::check("Pływające", "Super G", MenuCmd::ToggleFloating, m.floating));
                v.push(MenuItem::separator());
                for i in 0..WORKSPACES {
                    if i != m.workspace {
                        v.push(MenuItem::new(&format!("Przenieś na obszar {}", i + 1), "", MenuCmd::SendTo(i)));
                    }
                }
                v.push(MenuItem::separator());
                v.push(MenuItem::new("Zamknij", "Super Q", MenuCmd::Close));
            } else {
                v.push(MenuItem::disabled("Brak aktywnego okna", ""));
            }
        }
        _ => {}
    }
    v
}

pub const MENU_ROW: i32 = 28;
pub const MENU_SEP: i32 = 9;

pub struct Menu {
    pub hit: PanelHit,
    pub items: Vec<MenuItem>,
    pub rect: Rect,
    pub hover: Option<usize>,
}

impl Menu {
    pub fn new(hit: PanelHit, anchor: Rect, items: Vec<MenuItem>, screen: Rect) -> Menu {
        let w = items
            .iter()
            .map(|i| vise::text::measure(&i.label, 13, Weight::Regular) + vise::text::measure(i.hint, 12, Weight::Regular) + 80)
            .max()
            .unwrap_or(160)
            .max(200);
        let h = items.iter().map(|i| if i.is_separator() { MENU_SEP } else { MENU_ROW }).sum::<i32>() + 12;
        let x = anchor.x.min(screen.right() - w - 8).max(6);
        Menu { hit, items, rect: Rect::new(x, PANEL_H + 4, w, h), hover: None }
    }

    pub fn rows(&self) -> Vec<(usize, Rect)> {
        let mut y = self.rect.y + 6;
        let mut v = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            let h = if it.is_separator() { MENU_SEP } else { MENU_ROW };
            v.push((i, Rect::new(self.rect.x + 6, y, self.rect.w - 12, h)));
            y += h;
        }
        v
    }

    pub fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        self.rows().into_iter().find(|(i, r)| r.contains(x, y) && self.items[*i].cmd.is_some()).map(|(i, _)| i)
    }

    pub fn draw(&self, c: &mut Canvas, t: &Theme) {
        let p = t.palette;
        let r = self.rect;
        vise! { c =>
            shadow(r) { radius: 12; blur: 18; color: p.shadow.with_alpha(150); offset: 0, 8; }
            glass(r) { radius: 12; tint: t.panel_glass().with_alpha(235); border: 1, p.border; }
        }
        for (i, row) in self.rows() {
            let it = &self.items[i];
            if it.is_separator() {
                vise! { c =>
                    rect(Rect::new(row.x + 8, row.y + MENU_SEP / 2, row.w - 16, 1)) { fill: p.border; }
                }
                continue;
            }
            let hovered = self.hover == Some(i);
            let enabled = it.cmd.is_some();
            let fg = if hovered { t.on_accent() } else if enabled { p.text } else { p.text_faint };
            let hint_fg = if hovered { t.on_accent().fade(200) } else { p.text_faint };
            vise! { c =>
                if hovered {
                    rect(row) { radius: 7; fill: t.accent; }
                }
                if it.checked == Some(true) {
                    text("✓") { at: row.x + 9, row.y + 6; size: 13; weight: bold; color: fg; }
                }
                text(&it.label) { at: row.x + 28, row.y + 6; size: 13; color: fg; }
                text(it.hint) { inside: Rect::new(row.x, row.y, row.w - 10, row.h); align: right; size: 12; color: hint_fg; }
            }
        }
    }
}

pub struct Launcher {
    pub field: TextField,
    pub selected: usize,
    pub hover: Option<usize>,
}

pub const LAUNCHER_W: i32 = 600;
const LAUNCHER_COLS: i32 = 4;
const LAUNCHER_CELL: i32 = 120;

impl Launcher {
    pub fn new() -> Self {
        Launcher { field: TextField::default(), selected: 0, hover: None }
    }

    pub fn results(&self) -> Vec<AppKind> {
        let q = self.field.text.to_lowercase();
        AppKind::ALL
            .iter()
            .copied()
            .filter(|k| q.is_empty() || k.name().to_lowercase().contains(q.as_str()) || k.id().contains(q.as_str()))
            .collect()
    }

    pub fn rect(screen: Rect) -> Rect {
        let rows = (AppKind::ALL.len() as i32 + LAUNCHER_COLS - 1) / LAUNCHER_COLS;
        let h = 86 + rows * LAUNCHER_CELL + 18;
        Rect::new(screen.x + (screen.w - DOCK_W - LAUNCHER_W) / 2, screen.y + screen.h / 5, LAUNCHER_W, h)
    }

    pub fn cells(r: Rect, n: usize) -> Vec<Rect> {
        let x0 = r.x + (r.w - LAUNCHER_COLS * LAUNCHER_CELL) / 2;
        (0..n as i32).map(|i| Rect::new(x0 + (i % LAUNCHER_COLS) * LAUNCHER_CELL, r.y + 80 + (i / LAUNCHER_COLS) * LAUNCHER_CELL, LAUNCHER_CELL, LAUNCHER_CELL)).collect()
    }

    pub fn item_at(&self, r: Rect, x: i32, y: i32) -> Option<usize> {
        Self::cells(r, self.results().len()).iter().position(|c| c.inset(6).contains(x, y))
    }

    pub fn move_sel(&mut self, dx: i32, dy: i32) {
        let n = self.results().len() as i32;
        if n == 0 {
            return;
        }
        let s = (self.selected as i32 + dx + dy * LAUNCHER_COLS).clamp(0, n - 1);
        self.selected = s as usize;
    }

    pub fn draw(&self, c: &mut Canvas, t: &Theme, screen: Rect, now: u64) {
        let p = t.palette;
        let r = Self::rect(screen);
        let results = self.results();
        let field = Rect::new(r.x + 18, r.y + 18, r.w - 36, 44);
        let caret = (now / 530).is_multiple_of(2);
        vise! { c =>
            rect(screen) { fill: p.shadow.with_alpha(90); }
            shadow(r) { radius: 22; blur: 30; color: p.shadow.with_alpha(170); offset: 0, 14; }
            glass(r) { radius: 22; tint: t.window_glass(); border: 1, p.border; }
            rect(field) { radius: 12; fill: p.surface; border: 1, t.accent.fade(150); }
        }
        icons::draw_glyph(c, Glyph::Search, Rect::new(field.x + 12, field.y + 11, 22, 22), p.text_dim);
        let ty = field.y + (field.h - vise::text::metrics(16, Weight::Regular).height) / 2;
        if self.field.text.is_empty() {
            vise! { c =>
                text("Szukaj aplikacji…") { at: field.x + 44, ty; size: 16; color: p.text_faint; }
            }
        }
        self.field.draw(c, field.x + 44, ty, 16, p.text, caret.then_some(t.accent.lighten(40)));
        for (i, (kind, cell)) in results.iter().zip(Self::cells(r, results.len())).enumerate() {
            let sel = i == self.selected;
            let hov = self.hover == Some(i);
            let tile = Rect::new(cell.x + (cell.w - 60) / 2, cell.y + 12, 60, 60);
            vise! { c =>
                if sel || hov {
                    rect(cell.inset(6)) { radius: 14; fill: if sel { t.accent_soft() } else { p.surface }; }
                }
            }
            icons::app_tile(c, tile, *kind, t);
            vise! { c =>
                text(kind.name()) { inside: Rect::new(cell.x + 6, tile.bottom() + 8, cell.w - 12, 20); align: center; size: 12; weight: medium; color: p.text; max_width: cell.w - 16; }
            }
        }
        if results.is_empty() {
            vise! { c =>
                text("Brak wyników") { inside: Rect::new(r.x, r.y + 80, r.w, 80); align: center; size: 14; color: p.text_faint; }
            }
        }
    }
}

pub fn draw_lock(c: &mut Canvas, t: &Theme, alpha: u8, d: &DateTime, user: &str, hostname: &str, hint_on: bool) {
    let p = t.palette;
    let screen = c.bounds();
    let time = format!("{:02}:{:02}", d.hour, d.minute);
    let date = long_date(d);
    let card = screen.centered(300, 200).offset(0, 150);
    let avatar = Rect::new(card.x + (card.w - 84) / 2, card.y, 84, 84);
    c.faded(alpha, |c| {
        vise! { c =>
            glass(screen) { tint: p.shadow.with_alpha(110); }
            text(&time) { inside: Rect::new(0, screen.h / 2 - 210, screen.w, 120); align: center; size: 104; weight: bold; color: p.text; }
            text(&date) { inside: Rect::new(0, screen.h / 2 - 90, screen.w, 34); align: center; size: 20; weight: medium; color: p.text_dim; }
            shadow(avatar) { radius: 42; blur: 18; color: p.shadow.with_alpha(160); offset: 0, 6; }
            glass(avatar) { radius: 42; tint: t.panel_glass(); border: 2, t.accent.fade(200); }
        }
        let aw = 66;
        axolotl::draw(c, avatar.x + (avatar.w - aw) / 2 + 2, avatar.y + (avatar.h - axolotl::height_for(aw)) / 2, aw, None);
        let login = format!("{user}@{hostname}");
        let hint = Rect::new(card.x - 40, avatar.bottom() + 52, card.w + 80, 36);
        vise! { c =>
            text(&login) { inside: Rect::new(card.x - 100, avatar.bottom() + 12, card.w + 200, 28); align: center; size: 17; weight: bold; color: p.text; }
            glass(hint) { radius: 18; tint: t.panel_glass(); border: 1, p.border; }
            text("Naciśnij Enter lub kliknij, aby odblokować") { inside: hint; align: center; size: 13; color: if hint_on { p.text } else { p.text_dim }; }
        }
    });
}

pub fn draw_power(c: &mut Canvas, t: &Theme, alpha: u8, power: Power) {
    let p = t.palette;
    let screen = c.bounds();
    let label = match power {
        Power::Off => "Wyłączanie systemu…",
        Power::Reboot => "Ponowne uruchamianie…",
    };
    let lw = 180;
    let lh = axolotl::height_for(lw);
    let top = screen.h / 2 - lh / 2 - 40;
    c.faded(alpha, |c| {
        vise! { c =>
            rect(screen) { fill: p.sky_bottom.with_alpha(235); }
        }
        axolotl::draw(c, (screen.w - lw) / 2, top, lw, None);
        vise! { c =>
            text(label) { inside: Rect::new(0, top + lh + 30, screen.w, 30); align: center; size: 18; weight: medium; color: p.text; }
            text("Zapisywanie danych na dysku") { inside: Rect::new(0, top + lh + 62, screen.w, 22); align: center; size: 13; color: p.text_dim; }
        }
    });
}

pub struct Osd {
    pub text: String,
    pub until: u64,
    pub since: u64,
}

pub const OSD_MS: u64 = 1800;

impl Osd {
    pub fn rect(&self, screen: Rect) -> Rect {
        let w = vise::text::measure(&self.text, 14, Weight::Medium) + 40;
        Rect::new(screen.x + (screen.w - DOCK_W - w) / 2, PANEL_H + 16, w, 38)
    }

    pub fn draw(&self, c: &mut Canvas, t: &Theme, screen: Rect, now: u64) {
        let p = t.palette;
        let r = self.rect(screen);
        let fade_in = vise::anim::progress(self.since, now, 140);
        let fade_out = 1024 - vise::anim::progress(self.until.saturating_sub(250), now, 250);
        let a = (fade_in.min(fade_out) * 255 / 1024) as u8;
        c.faded(a, |c| {
            vise! { c =>
                shadow(r) { radius: 19; blur: 16; color: p.shadow.with_alpha(140); offset: 0, 6; }
                glass(r) { radius: 19; tint: t.panel_glass(); border: 1, t.accent.fade(120); }
                text(&self.text) { inside: r; align: center; size: 14; weight: medium; color: p.text; }
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Cursor {
    Arrow,
    Move,
    ResizeH,
    ResizeV,
    ResizeNwse,
    ResizeNesw,
    Hand,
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
