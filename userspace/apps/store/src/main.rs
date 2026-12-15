#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use sys_app::sys_widgets::app::{App as Entry, app_tile_of};
use sys_app::sys_widgets::{Column, Row, Ui, child, id};
use sys_app::vise::{Align, Color, Rect, Weight};
use sys_app::{App, Control, Frame};
use sys_shell::apps::{APPS_DIR, Catalog, Launcher, set_user_pin};

rt::entry!(main);

const CATALOG: &str = "/usr/share/store/catalog.conf";
const CARD_H: i32 = 96;
const SIDEBAR: i32 = 190;

struct Item {
    id: String,
    name: String,
    category: String,
    summary: String,
    binary: String,
    terminal: bool,
    entry: Option<Entry>,
}

impl Item {
    fn installed(&self) -> bool {
        rt::fs::read(&self.binary).map(|b| !b.is_empty()).unwrap_or(false)
    }
}

fn parse_catalog(text: &str, apps: &Catalog) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for block in text.split("\n\n") {
        let mut item = Item { id: String::new(), name: String::new(), category: String::from("Inne"), summary: String::new(), binary: String::new(), terminal: false, entry: None };
        for (k, v) in sys_app::sys_theme::pairs(block) {
            match k {
                "id" => item.id = v.into(),
                "name" => item.name = v.into(),
                "category" => item.category = v.into(),
                "summary" => item.summary = v.into(),
                "binary" => item.binary = v.into(),
                "terminal" => item.terminal = v == "true",
                _ => {}
            }
        }
        if item.id.is_empty() {
            continue;
        }
        item.entry = apps.find(&item.id).cloned();
        if let Some(e) = &item.entry {
            if item.name.is_empty() {
                item.name = e.name.clone();
            }
            if item.binary.is_empty() {
                item.binary = e.exec.clone();
            }
        }
        items.push(item);
    }
    for app in &apps.apps {
        if !items.iter().any(|i| i.id == app.id) {
            items.push(Item { id: app.id.clone(), name: app.name.clone(), category: String::from("Inne"), summary: String::new(), binary: app.exec.clone(), terminal: false, entry: Some(app.clone()) });
        }
    }
    items
}

struct Store {
    items: Vec<Item>,
    category: usize,
    categories: Vec<String>,
    query: String,
    scroll: i32,
    launcher: Launcher,
    status: String,
}

impl Store {
    fn load() -> Store {
        let apps = Catalog::load(APPS_DIR);
        let text = rt::fs::read_to_string(CATALOG).unwrap_or_default();
        let items = parse_catalog(&text, &apps);
        let mut categories = alloc::vec![String::from("Wszystko")];
        for item in &items {
            if !categories.contains(&item.category) {
                categories.push(item.category.clone());
            }
        }
        Store { items, category: 0, categories, query: String::new(), scroll: 0, launcher: Launcher::default(), status: String::new() }
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        (0..self.items.len())
            .filter(|&i| {
                let item = &self.items[i];
                (self.category == 0 || item.category == self.categories[self.category]) && (q.is_empty() || item.name.to_lowercase().contains(&q) || item.summary.to_lowercase().contains(&q))
            })
            .collect()
    }

    fn open(&mut self, index: usize) {
        let item = &self.items[index];
        let result = match (&item.entry, item.terminal) {
            (_, true) => self.launcher.run("/usr/bin/kterm", &[]).map(|_| format!("Otwarto terminal — wpisz: {}", item.binary.rsplit('/').next().unwrap_or(""))),
            (Some(entry), false) => self.launcher.launch(entry).map(|_| format!("Uruchamianie: {}", item.name)),
            (None, false) => self.launcher.run(&item.binary, &[]).map(|_| format!("Uruchamianie: {}", item.name)),
        };
        self.status = result.unwrap_or_else(|_| format!("Nie można uruchomić {}", item.name));
    }

    fn toggle_pin(&mut self, index: usize) {
        let Some(entry) = self.items[index].entry.as_mut() else { return };
        let pinned = !entry.pinned;
        self.status = match set_user_pin(&entry.id, pinned) {
            Ok(()) => {
                entry.pinned = pinned;
                format!("{} {} docka (po ponownym zalogowaniu).", entry.name, if pinned { "dodano do" } else { "usunięto z" })
            }
            Err(e) => format!("Nie można zapisać ustawień docka: {}", e.message()),
        };
    }

    fn card(&mut self, ui: &mut Ui, r: Rect, index: usize) {
        let p = ui.theme.palette;
        ui.canvas.fill_rounded(r, ui.theme.metrics.radius, p.surface);
        ui.canvas.stroke_rounded(r, ui.theme.metrics.radius, 1, p.border);
        let item = &self.items[index];
        let tile = Rect::new(r.x + 14, r.y + 14, 64, 64);
        app_tile_of(ui.canvas, tile, item.entry.as_ref(), Color::hex(0x5B5F7A));
        let text_x = tile.right() + 14;
        let text_w = r.right() - text_x - 230;
        ui.text(Rect::new(text_x, r.y + 14, text_w, 22), &item.name, 15, Weight::Bold, p.text, Align::Left);
        ui.text(Rect::new(text_x, r.y + 38, text_w, 18), &item.category, 12, Weight::Medium, p.accent, Align::Left);
        ui.text(Rect::new(text_x, r.y + 58, text_w, 18), &item.summary, 12, Weight::Regular, p.text_dim, Align::Left);
        let installed = item.installed();
        let has_entry = item.entry.is_some();
        let pinned = item.entry.as_ref().is_some_and(|e| e.pinned);
        let mut row = Row::new(Rect::new(r.right() - 224, r.y + (r.h - 34) / 2, 210, 34), 8);
        if !installed {
            ui.text(row.from_right(140), "Niedostępne w obrazie", 12, Weight::Medium, p.text_dim, Align::Right);
            return;
        }
        if ui.button_with(child(id("open"), index), row.from_right(100), "Otwórz", true).clicked {
            self.open(index);
        }
        if has_entry && ui.button_with(child(id("pin"), index), row.from_right(100), if pinned { "Odepnij" } else { "Przypnij" }, false).clicked {
            self.toggle_pin(index);
        }
    }
}

impl App for Store {
    fn title(&self) -> String {
        String::from("Sklep")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let p = ui.theme.palette;
        let side = Rect::new(area.x, area.y, SIDEBAR, area.h);
        ui.canvas.fill_rect(side, p.surface);
        let mut col = Column::new(side.inset(12), 4);
        ui.heading(col.next(36), "Sklep");
        col.skip(6);
        for i in 0..self.categories.len() {
            let r = col.next(34);
            let resp = ui.interact(child(id("category"), i), r);
            if i == self.category {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.accent.fade(70));
            } else if resp.hovered {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.hover);
            }
            ui.text(r.inset_x(12), &self.categories[i].clone(), 14, Weight::Medium, p.text, Align::Left);
            if resp.clicked {
                self.category = i;
                self.scroll = 0;
            }
        }
        let main = Rect::new(area.x + SIDEBAR, area.y, area.w - SIDEBAR, area.h).inset(20);
        let mut col = Column::new(main, 10);
        ui.text_field(id("search"), col.next(36), &mut self.query, "Szukaj aplikacji…");
        let status_h = if self.status.is_empty() { 0 } else { 26 };
        let list = Rect::new(main.x, main.y + 46, main.w, main.h - 46 - status_h);
        let visible = self.visible();
        let total = visible.len() as i32 * (CARD_H + 10);
        self.scroll = (self.scroll - ui.input.scroll * 40).clamp(0, (total - list.h).max(0));
        let clip = ui.canvas.push_clip(list);
        for (n, &index) in visible.iter().enumerate() {
            let r = Rect::new(list.x, list.y + n as i32 * (CARD_H + 10) - self.scroll, list.w, CARD_H);
            if r.bottom() >= list.y && r.y <= list.bottom() {
                self.card(ui, r, index);
            }
        }
        if visible.is_empty() {
            ui.text(list, "Nic nie znaleziono", 14, Weight::Regular, p.text_dim, Align::Center);
        }
        ui.canvas.restore_clip(clip);
        if status_h > 0 {
            ui.text(Rect::new(main.x, main.bottom() - 22, main.w, 22), &self.status.clone(), 13, Weight::Medium, p.accent, Align::Left);
        }
        Control::Continue
    }

    fn tick(&mut self, _now: u64) -> Control {
        self.launcher.reap();
        Control::Continue
    }
}

fn main() {
    let mut app = Store::load();
    sys_app::run(&mut app, 980, 660);
}
