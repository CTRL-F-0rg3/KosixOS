use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vise::{Canvas, Rect, Weight, vise};

use super::{Action, App, AppKind, Ctx, Pointer};
use crate::icons::{self, Glyph};
use crate::storage::{self, Entry, human_size};

const SIDEBAR: i32 = 176;
const TOOLBAR: i32 = 44;
const STATUS: i32 = 28;
const CELL_W: i32 = 104;
const CELL_H: i32 = 104;

struct Place {
    name: &'static str,
    path: &'static str,
    glyph: Glyph,
}

const FAVORITES: [Place; 6] = [
    Place { name: "Ostatnie", path: "", glyph: Glyph::Clock },
    Place { name: "Pulpit", path: "/home/Pulpit", glyph: Glyph::Desktop },
    Place { name: "Dokumenty", path: "/home/Dokumenty", glyph: Glyph::Document },
    Place { name: "Obrazy", path: "/home/Obrazy", glyph: Glyph::Picture },
    Place { name: "Pobrane", path: "/home/Pobrane", glyph: Glyph::Download },
    Place { name: "Muzyka", path: "/home/Muzyka", glyph: Glyph::Music },
];

const PLACES: [Place; 4] = [
    Place { name: "Katalog domowy", path: "/home", glyph: Glyph::Home },
    Place { name: "Dysk systemowy", path: "/", glyph: Glyph::Disk },
    Place { name: "Partycja startowa", path: "boot:/", glyph: Glyph::Disk },
    Place { name: "System", path: "sys:/", glyph: Glyph::Chip },
];

#[derive(Clone)]
struct Item {
    name: String,
    path: String,
    is_dir: bool,
    size: u64,
}

pub struct Files {
    path: String,
    items: Vec<Item>,
    history: Vec<String>,
    future: Vec<String>,
    recent: Vec<String>,
    selected: Option<usize>,
    hover: Option<usize>,
    hover_place: Option<usize>,
    scroll: i32,
    error: Option<String>,
}

impl Files {
    pub fn new(ctx: &Ctx) -> Self {
        let mut f = Files {
            path: String::new(),
            items: Vec::new(),
            history: Vec::new(),
            future: Vec::new(),
            recent: Vec::new(),
            selected: None,
            hover: None,
            hover_place: None,
            scroll: 0,
            error: None,
        };
        f.load("/home", ctx);
        f
    }

    fn load(&mut self, path: &str, ctx: &Ctx) {
        self.path = String::from(path);
        self.selected = None;
        self.scroll = 0;
        self.error = None;
        if path.is_empty() {
            self.items = self
                .recent
                .iter()
                .rev()
                .map(|p| Item { name: p.rsplit('/').next().unwrap_or(p).into(), path: p.clone(), is_dir: false, size: 0 })
                .collect();
            return;
        }
        match ctx.storage.list(path) {
            Ok(list) => {
                self.items = list
                    .into_iter()
                    .map(|e: Entry| Item { path: storage::join(path, &e.name), name: e.name, is_dir: e.is_dir, size: e.size })
                    .collect()
            }
            Err(e) => {
                self.items.clear();
                self.error = Some(format!("Nie można otworzyć {path}: {}", e.message()));
            }
        }
    }

    fn reload(&mut self, ctx: &Ctx) {
        let (path, selected) = (self.path.clone(), self.selected);
        let scroll = self.scroll;
        self.load(&path, ctx);
        self.selected = selected.filter(|&i| i < self.items.len());
        self.scroll = scroll;
    }

    fn writable(&self) -> bool {
        !self.path.is_empty() && !storage::has_scheme(&self.path)
    }

    fn new_folder(&mut self, ctx: &mut Ctx) {
        if !self.writable() {
            ctx.act(Action::Notify(String::from("Tutaj nie można tworzyć folderów")));
            return;
        }
        let name = (1..)
            .map(|i| if i == 1 { String::from("Nowy folder") } else { format!("Nowy folder {i}") })
            .find(|n| !self.items.iter().any(|it| it.name == *n))
            .unwrap_or_default();
        match rt::fs::mkdir(&storage::join(&self.path, &name)) {
            Ok(()) => {
                self.reload(ctx);
                self.selected = self.items.iter().position(|it| it.name == name);
            }
            Err(e) => ctx.act(Action::Notify(format!("Nie utworzono folderu: {}", e.message()))),
        }
    }

    fn delete_selected(&mut self, ctx: &mut Ctx) {
        let Some(item) = self.selected.and_then(|i| self.items.get(i)).cloned() else { return };
        if !self.writable() {
            ctx.act(Action::Notify(String::from("Tego miejsca nie można modyfikować")));
            return;
        }
        match rt::fs::remove(&item.path) {
            Ok(()) => {
                self.recent.retain(|p| *p != item.path);
                ctx.act(Action::Notify(format!("Usunięto {}", item.name)));
                self.reload(ctx);
            }
            Err(e) => ctx.act(Action::Notify(format!("Nie usunięto {}: {}", item.name, e.message()))),
        }
    }

    fn navigate(&mut self, path: &str, ctx: &Ctx) {
        if self.path != path {
            self.history.push(self.path.clone());
            self.future.clear();
        }
        self.load(path, ctx);
    }

    fn open(&mut self, i: usize, ctx: &mut Ctx) {
        let Some(item) = self.items.get(i).cloned() else { return };
        if item.is_dir {
            self.navigate(&item.path, ctx);
        } else {
            self.recent.retain(|p| *p != item.path);
            self.recent.push(item.path.clone());
            ctx.act(Action::OpenFile(item.path));
        }
    }

    fn grid(area: Rect) -> Rect {
        Rect::new(area.x + SIDEBAR + 12, area.y + TOOLBAR + 8, area.w - SIDEBAR - 24, area.h - TOOLBAR - STATUS - 12)
    }

    fn columns(grid: Rect) -> i32 {
        (grid.w / CELL_W).max(1)
    }

    fn cell(&self, grid: Rect, i: usize) -> Rect {
        let cols = Self::columns(grid);
        let (col, row) = (i as i32 % cols, i as i32 / cols);
        Rect::new(grid.x + col * CELL_W, grid.y + row * CELL_H - self.scroll, CELL_W - 6, CELL_H - 6)
    }

    fn content_height(&self, grid: Rect) -> i32 {
        let cols = Self::columns(grid);
        (self.items.len() as i32 + cols - 1) / cols * CELL_H
    }

    fn place_rects(area: Rect) -> Vec<Rect> {
        let mut out = Vec::new();
        let mut y = area.y + 34;
        for _ in FAVORITES.iter() {
            out.push(Rect::new(area.x + 10, y, SIDEBAR - 20, 28));
            y += 30;
        }
        y += 30;
        for _ in PLACES.iter() {
            out.push(Rect::new(area.x + 10, y, SIDEBAR - 20, 28));
            y += 30;
        }
        out
    }

    fn place(i: usize) -> &'static Place {
        if i < FAVORITES.len() { &FAVORITES[i] } else { &PLACES[i - FAVORITES.len()] }
    }

    fn crumb(&self) -> String {
        if let Some(place) = PLACES.iter().find(|p| p.path == self.path) {
            return String::from(place.name);
        }
        match self.path.as_str() {
            "" => String::from("Ostatnie"),
            p => {
                let rel = p.strip_prefix("/home").map(|r| format!("Katalog domowy{r}")).unwrap_or_else(|| String::from(p));
                rel.trim_end_matches('/').replace(":/", "  ›  ").replace('/', "  ›  ")
            }
        }
    }

    fn toolbar_buttons(area: Rect) -> (Rect, Rect) {
        let y = area.y + 8;
        (Rect::new(area.x + SIDEBAR + 12, y, 28, 28), Rect::new(area.x + SIDEBAR + 44, y, 28, 28))
    }

    fn action_buttons(area: Rect) -> (Rect, Rect) {
        let y = area.y + 8;
        (Rect::new(area.right() - 72, y, 28, 28), Rect::new(area.right() - 40, y, 28, 28))
    }
}

impl App for Files {
    fn kind(&self) -> AppKind {
        AppKind::Files
    }

    fn default_size(&self) -> (i32, i32) {
        (760, 470)
    }

    fn min_size(&self) -> (i32, i32) {
        (480, 300)
    }

    fn menus(&self) -> &'static [&'static str] {
        &["Plik", "Edycja", "Widok", "Przejdź", "Okno"]
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        let t = ctx.theme;
        let p = t.palette;
        let sidebar = Rect::new(area.x, area.y, SIDEBAR, area.h);
        let places = Self::place_rects(area);
        let grid = Self::grid(area);
        let (back, fwd) = Self::toolbar_buttons(area);
        let status = Rect::new(area.x + SIDEBAR, area.bottom() - STATUS, area.w - SIDEBAR, STATUS);
        let crumb = self.crumb();
        let active_place = (0..places.len()).find(|&i| Self::place(i).path == self.path);
        let (new_dir, trash) = Self::action_buttons(area);
        let writable = self.writable();
        let can_delete = writable && self.selected.is_some();
        let fs_label = match self.path.split_once(':') {
            Some(("boot", _)) => "FAT, tylko odczyt",
            Some(("sys", _)) => "schemat sys:",
            _ => ctx.storage.fs_name(),
        };
        let summary = format!(
            "{} elementów  ·  {}  ·  {}",
            self.items.len(),
            fs_label,
            if ctx.storage.model.is_empty() { "brak dysku" } else { ctx.storage.model.as_str() }
        );
        vise! { c =>
            rect(sidebar) { radii: 0, 0, 0, t.radius; fill: p.surface; }
            rect(Rect::new(sidebar.right() - 1, sidebar.y, 1, sidebar.h)) { fill: p.border; }
            text("ULUBIONE") { at: area.x + 18, area.y + 12; size: 10; weight: bold; color: p.text_faint; }
            text("MIEJSCA") { at: area.x + 18, places[FAVORITES.len()].y - 22; size: 10; weight: bold; color: p.text_faint; }
            for (i, r) in places.iter().enumerate() {
                let place = Self::place(i);
                let active = active_place == Some(i);
                if active {
                    rect(*r) { radius: 8; fill: t.accent_soft(); }
                } else if self.hover_place == Some(i) {
                    rect(*r) { radius: 8; fill: p.surface_hover; }
                }
                {
                    icons::draw_glyph(c, place.glyph, Rect::new(r.x + 8, r.y + 5, 18, 18), if active { t.accent.lighten(60) } else { p.text_dim });
                }
                text(place.name) { at: r.x + 34, r.y + 5; size: 13; weight: if active { Weight::Medium } else { Weight::Regular }; color: p.text; }
            }
            rect(back) { radius: 8; fill: p.surface; }
            rect(fwd) { radius: 8; fill: p.surface; }
            {
                let dim = |on: bool| if on { p.text } else { p.text_faint };
                icons::draw_glyph(c, Glyph::Back, back.inset(5), dim(!self.history.is_empty()));
                icons::draw_glyph(c, Glyph::Forward, fwd.inset(5), dim(!self.future.is_empty()));
            }
            text(&crumb) { at: fwd.right() + 14, back.y + 5; size: 14; weight: medium; color: p.text; max_width: new_dir.x - fwd.right() - 28; }
            rect(new_dir) { radius: 8; fill: p.surface; }
            rect(trash) { radius: 8; fill: p.surface; }
            {
                icons::draw_glyph(c, Glyph::Plus, new_dir.inset(6), if writable { p.text } else { p.text_faint });
                icons::draw_glyph(c, Glyph::Trash, trash.inset(5), if can_delete { p.close } else { p.text_faint });
            }
            rect(Rect::new(area.x + SIDEBAR, area.y + TOOLBAR, area.w - SIDEBAR, 1)) { fill: p.border.fade(150); }
            rect(Rect::new(status.x, status.y, status.w, 1)) { fill: p.border.fade(150); }
            text(&summary) { at: status.x + 14, status.y + 6; size: 11; color: p.text_faint; }
        }

        if let Some(err) = &self.error {
            vise! { c =>
                text(err) { inside: grid; align: center; size: 14; color: p.text_dim; }
            }
            return;
        }
        if self.items.is_empty() {
            let msg = if self.path.is_empty() { "Brak ostatnio otwieranych plików" } else { "Ten folder jest pusty" };
            vise! { c =>
                text(msg) { inside: grid; align: center; size: 14; color: p.text_faint; }
            }
            return;
        }
        let selected = self.selected;
        let hover = self.hover;
        c.clipped(grid, |c| {
            for (i, item) in self.items.iter().enumerate() {
                let cell = self.cell(grid, i);
                if !cell.intersects(&grid) {
                    continue;
                }
                let icon = Rect::new(cell.x + (cell.w - 62) / 2, cell.y + 4, 62, 62);
                let label = Rect::new(cell.x, cell.y + 68, cell.w, 22);
                vise! { c =>
                    if selected == Some(i) {
                        rect(cell) { radius: 10; fill: t.accent_soft(); border: 1, t.accent.with_alpha(120); }
                    } else if hover == Some(i) {
                        rect(cell) { radius: 10; fill: p.surface_hover; }
                    }
                    {
                        if item.is_dir {
                            icons::folder(c, icon, t);
                        } else {
                            icons::document(c, icon, t, &item.name);
                        }
                    }
                    text(&item.name) { inside: label; align: center; size: 12; color: p.text; max_width: cell.w - 8; }
                }
            }
        });
        ui_scroll(c, grid, self.scroll, self.content_height(grid), ctx);
        if let Some(i) = self.selected.filter(|&i| !self.items[i].is_dir && self.items[i].size > 0) {
            let size = human_size(self.items[i].size);
            vise! { c =>
                text(&size) { inside: Rect::new(status.x, status.y, status.w - 14, status.h); align: right; size: 11; color: p.text_faint; }
            }
        }
    }

    fn pointer(&mut self, ev: Pointer, area: Rect, ctx: &mut Ctx) -> bool {
        let grid = Self::grid(area);
        let places = Self::place_rects(area);
        let item_at = |s: &Self, x: i32, y: i32| -> Option<usize> {
            if !grid.contains(x, y) {
                return None;
            }
            (0..s.items.len()).find(|&i| s.cell(grid, i).contains(x, y))
        };
        match ev {
            Pointer::Down { x, y, double, .. } => {
                let (back, fwd) = Self::toolbar_buttons(area);
                if back.contains(x, y) {
                    if let Some(prev) = self.history.pop() {
                        self.future.push(self.path.clone());
                        self.load(&prev, ctx);
                    }
                    return true;
                }
                if fwd.contains(x, y) {
                    if let Some(next) = self.future.pop() {
                        self.history.push(self.path.clone());
                        self.load(&next, ctx);
                    }
                    return true;
                }
                let (new_dir, trash) = Self::action_buttons(area);
                if new_dir.contains(x, y) {
                    self.new_folder(ctx);
                    return true;
                }
                if trash.contains(x, y) {
                    self.delete_selected(ctx);
                    return true;
                }
                if let Some(i) = places.iter().position(|r| r.contains(x, y)) {
                    let path = Self::place(i).path;
                    self.navigate(path, ctx);
                    return true;
                }
                let hit = item_at(self, x, y);
                if double
                    && let Some(i) = hit {
                        self.open(i, ctx);
                        return true;
                    }
                let changed = hit != self.selected;
                self.selected = hit;
                changed
            }
            Pointer::Move { x, y, .. } => {
                let h = item_at(self, x, y);
                let hp = places.iter().position(|r| r.contains(x, y));
                let changed = h != self.hover || hp != self.hover_place;
                self.hover = h;
                self.hover_place = hp;
                changed
            }
            Pointer::Scroll { dy, .. } => {
                let max = (self.content_height(grid) - grid.h).max(0);
                let s = (self.scroll + dy * 40).clamp(0, max);
                let changed = s != self.scroll;
                self.scroll = s;
                changed
            }
            Pointer::Leave => {
                let changed = self.hover.is_some() || self.hover_place.is_some();
                self.hover = None;
                self.hover_place = None;
                changed
            }
            _ => false,
        }
    }

    fn key(&mut self, ev: &crate::input::KeyEvent, ctx: &mut Ctx) -> bool {
        use crate::input::Key;
        if !ev.pressed {
            return false;
        }
        if ev.mods.ctrl && ev.mods.shift && ev.key == Key::Char('n') {
            self.new_folder(ctx);
            return true;
        }
        if ev.key == Key::F(5) {
            self.reload(ctx);
            return true;
        }
        if self.items.is_empty() {
            return false;
        }
        let n = self.items.len();
        let cur = self.selected.unwrap_or(0);
        let next = match ev.key {
            Key::Right => (cur + 1).min(n - 1),
            Key::Left => cur.saturating_sub(1),
            Key::Down => (cur + 6).min(n - 1),
            Key::Up => cur.saturating_sub(6),
            Key::Enter => {
                self.open(cur, ctx);
                return true;
            }
            Key::Delete => {
                self.delete_selected(ctx);
                return true;
            }
            Key::Backspace => {
                let parent = storage::parent(&self.path);
                if !self.path.is_empty() && parent != self.path {
                    self.navigate(&parent, ctx);
                }
                return true;
            }
            _ => return false,
        };
        self.selected = Some(next);
        true
    }

    fn title(&self) -> String {
        String::from("Pliki")
    }
}

fn ui_scroll(c: &mut Canvas, grid: Rect, offset: i32, content: i32, ctx: &Ctx) {
    crate::ui::scrollbar(c, grid, offset, content, ctx.theme);
}
