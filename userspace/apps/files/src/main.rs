#![no_std]
#![no_main]

//! Pliki: the file manager. Browses folders, opens files with the right
//! program, copies, moves, renames and deletes (through the trash).

extern crate alloc;

mod kinds;
mod ops;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::i18n::{tr, trf};
use sys_app::sys_widgets::icons::{Icon, draw_icon};
use sys_app::sys_widgets::menu::{Menu, MenuItem, MenuResult};
use sys_app::sys_widgets::{Row, TextEdit, Ui, child, id};
use sys_app::vise::{Align, Rect, Weight};
use sys_app::{App, Control, Frame};
use sys_shell::Launcher;

use kinds::Kind;
use ops::{Entry, Trash};

rt::entry!(main);

const TOOLBAR_H: i32 = 52;
const SIDEBAR_W: i32 = 200;
const HEADER_H: i32 = 28;
const ROW_H: i32 = 32;
const STATUS_H: i32 = 28;
const SIZE_W: i32 = 110;
const TYPE_W: i32 = 170;

const KEY_A: u16 = 0x04;
const KEY_C: u16 = 0x06;
const KEY_H: u16 = 0x0B;
const KEY_L: u16 = 0x0F;
const KEY_N: u16 = 0x11;
const KEY_V: u16 = 0x19;
const KEY_X: u16 = 0x1B;
const KEY_ENTER: u16 = 0x28;
const KEY_ESC: u16 = 0x29;
const KEY_BACKSPACE: u16 = 0x2A;
const KEY_F2: u16 = 0x3B;
const KEY_F5: u16 = 0x3E;
const KEY_DELETE: u16 = 0x4C;
const KEY_RIGHT: u16 = 0x4F;
const KEY_LEFT: u16 = 0x50;
const KEY_DOWN: u16 = 0x51;
const KEY_UP: u16 = 0x52;
const MOD_SHIFT: u8 = 1;
const MOD_CTRL: u8 = 2;
const MOD_ALT: u8 = 4;

struct Place {
    name: &'static str,
    path: String,
    icon: Icon,
}

enum Clip {
    Copy(Vec<String>),
    Cut(Vec<String>),
}

enum Dialog {
    Rename { path: String, name: String },
    NewFolder { name: String },
    NewFile { name: String },
    Delete { paths: Vec<String> },
}

#[derive(Clone, Copy)]
enum MenuKind {
    Selection,
    Background,
}

struct Files {
    trash: Trash,
    places: Vec<Place>,
    dir: String,
    all: Vec<Entry>,
    /// Indices into `all` of what is shown (hidden files and the filter apply).
    shown: Vec<usize>,
    selected: Vec<usize>,
    anchor: Option<usize>,
    back: Vec<String>,
    forward: Vec<String>,
    error: Option<String>,
    path_edit: Option<String>,
    filter: String,
    show_hidden: bool,
    scroll: i32,
    clip: Option<Clip>,
    menu: Option<(Menu, MenuKind)>,
    dialog: Option<Dialog>,
    focus_dialog: bool,
    status: Option<(String, bool)>,
    mods: u8,
    launcher: Launcher,
    list_rect: Rect,
}

fn places(home: &str) -> Vec<Place> {
    let mut list = vec![Place { name: "Katalog domowy", path: String::from(home), icon: Icon::Home }];
    for (dir, icon) in [("Pulpit", Icon::Monitor), ("Dokumenty", Icon::Text), ("Pobrane", Icon::ChevronDown), ("Muzyka", Icon::Music), ("Obrazy", Icon::Image), ("Wideo", Icon::Play)] {
        let path = ops::join(home, dir);
        // the usual folders are made on first use, like xdg-user-dirs does
        if rt::fs::exists(&path) || (dir != "Pulpit" && rt::fs::mkdir(&path).is_ok()) {
            list.push(Place { name: dir, path, icon });
        }
    }
    list.push(Place { name: "System", path: String::from("/"), icon: Icon::Monitor });
    list
}

impl Files {
    fn new(start: &str) -> Files {
        let home = rt::env::var("HOME").map(String::from).unwrap_or_else(|| String::from("/"));
        let mut f = Files {
            trash: Trash::new(&home),
            places: places(&home),
            dir: String::new(),
            all: Vec::new(),
            shown: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            back: Vec::new(),
            forward: Vec::new(),
            error: None,
            path_edit: None,
            filter: String::new(),
            show_hidden: false,
            scroll: 0,
            clip: None,
            menu: None,
            dialog: None,
            focus_dialog: false,
            status: None,
            mods: 0,
            launcher: Launcher::default(),
            list_rect: Rect::new(0, 0, 0, 0),
        };
        f.load(start);
        f
    }

    fn in_trash(&self) -> bool {
        self.trash.contains(&self.dir)
    }

    fn load(&mut self, dir: &str) {
        self.dir = String::from(dir);
        match ops::list(dir) {
            Ok(entries) => {
                self.all = entries;
                self.error = None;
            }
            Err(e) => {
                self.all = Vec::new();
                self.error = Some(trf("Nie można otworzyć folderu: {}", &[e.message()]));
            }
        }
        self.selected.clear();
        self.anchor = None;
        self.scroll = 0;
        self.status = None;
        self.refilter();
    }

    fn reload(&mut self) {
        let keep: Vec<String> = self.selected_paths();
        let scroll = self.scroll;
        let status = self.status.take();
        let dir = self.dir.clone();
        self.load(&dir);
        self.status = status;
        self.selected = self.shown.iter().enumerate().filter(|&(_, &i)| keep.contains(&self.all[i].path)).map(|(n, _)| n).collect();
        self.scroll = scroll;
    }

    fn refilter(&mut self) {
        let needle = self.filter.to_lowercase();
        self.shown = (0..self.all.len())
            .filter(|&i| self.show_hidden || !self.all[i].hidden())
            .filter(|&i| needle.is_empty() || self.all[i].name.to_lowercase().contains(&needle))
            .collect();
        self.selected.retain(|&s| s < self.shown.len());
    }

    fn go(&mut self, dir: &str) {
        if dir == self.dir {
            return;
        }
        if !rt::fs::stat(dir).is_ok_and(|s| s.is_dir()) {
            self.say(trf("Nie ma takiego folderu: {}", &[dir]), true);
            return;
        }
        self.back.push(core::mem::take(&mut self.dir));
        self.forward.clear();
        self.filter.clear();
        self.load(dir);
    }

    fn go_back(&mut self) {
        if let Some(dir) = self.back.pop() {
            self.forward.push(core::mem::take(&mut self.dir));
            self.load(&dir);
        }
    }

    fn go_forward(&mut self) {
        if let Some(dir) = self.forward.pop() {
            self.back.push(core::mem::take(&mut self.dir));
            self.load(&dir);
        }
    }

    fn go_up(&mut self) {
        if let Some(p) = ops::parent(&self.dir) {
            self.go(&p);
        }
    }

    fn entry(&self, row: usize) -> &Entry {
        &self.all[self.shown[row]]
    }

    fn selected_paths(&self) -> Vec<String> {
        self.selected.iter().filter(|&&r| r < self.shown.len()).map(|&r| self.entry(r).path.clone()).collect()
    }

    fn say(&mut self, text: String, error: bool) {
        self.status = Some((text, error));
    }

    fn open_row(&mut self, row: usize) {
        let (path, is_dir, name) = {
            let e = self.entry(row);
            (e.path.clone(), e.is_dir, e.name.clone())
        };
        if is_dir {
            self.go(&path);
            return;
        }
        let k = kinds::kind(&name, false);
        match kinds::opener(&path, k) {
            Some((program, args)) => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                match self.launcher.run(&program, &refs) {
                    Ok(_) => self.say(trf("Otwieranie {}…", &[&name]), false),
                    Err(e) => self.say(trf("Nie udało się uruchomić {}: {}", &[&program, &format!("{e:?}")]), true),
                }
            }
            None => self.say(trf("Brak programu do otwarcia {}", &[&name]), true),
        }
    }

    fn select_only(&mut self, row: usize) {
        self.selected = vec![row];
        self.anchor = Some(row);
    }

    fn click_row(&mut self, row: usize) {
        if self.mods & MOD_CTRL != 0 {
            match self.selected.iter().position(|&r| r == row) {
                Some(at) => {
                    self.selected.remove(at);
                }
                None => self.selected.push(row),
            }
            self.anchor = Some(row);
        } else if self.mods & MOD_SHIFT != 0 && self.anchor.is_some() {
            let a = self.anchor.unwrap_or(row);
            self.selected = (a.min(row)..=a.max(row)).collect();
        } else {
            self.select_only(row);
        }
    }

    fn copy(&mut self, cut: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        let n = format!("{}", paths.len());
        self.say(if cut { trf("Wycięto: {}", &[&n]) } else { trf("Skopiowano: {}", &[&n]) }, false);
        self.clip = Some(if cut { Clip::Cut(paths) } else { Clip::Copy(paths) });
    }

    fn paste(&mut self) {
        let Some(clip) = self.clip.take() else { return };
        let (paths, cut) = match &clip {
            Clip::Copy(p) => (p.clone(), false),
            Clip::Cut(p) => (p.clone(), true),
        };
        let mut done = 0;
        let mut failed = None;
        for from in &paths {
            let name = ops::free_name(&self.dir, ops::name_of(from));
            let to = ops::join(&self.dir, &name);
            let result = if cut { ops::move_to(from, &to) } else { ops::copy_all(from, &to) };
            match result {
                Ok(()) => done += 1,
                Err(e) => failed = Some((String::from(ops::name_of(from)), e)),
            }
        }
        if !cut {
            self.clip = Some(clip);
        }
        self.reload();
        match failed {
            Some((name, e)) => self.say(trf("Nie udało się wkleić {}: {}", &[&name, e.message()]), true),
            None => self.say(trf("Wklejono: {}", &[&format!("{done}")]), false),
        }
    }

    fn trash_selected(&mut self) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        if self.in_trash() {
            self.dialog = Some(Dialog::Delete { paths });
            return;
        }
        let mut moved = 0;
        for p in &paths {
            match self.trash.put(p) {
                Ok(()) => moved += 1,
                Err(e) => {
                    self.say(trf("Nie można przenieść do kosza {}: {}", &[ops::name_of(p), e.message()]), true);
                    self.reload();
                    return;
                }
            }
        }
        self.reload();
        self.say(trf("Przeniesiono do kosza: {}", &[&format!("{moved}")]), false);
    }

    fn delete(&mut self, paths: &[String]) {
        for p in paths {
            let result = if self.trash.contains(p) { self.trash.forget(ops::name_of(p)) } else { ops::remove_all(p) };
            if let Err(e) = result {
                self.say(trf("Nie można usunąć {}: {}", &[ops::name_of(p), e.message()]), true);
                self.reload();
                return;
            }
        }
        self.reload();
        self.say(trf("Usunięto: {}", &[&format!("{}", paths.len())]), false);
    }

    fn restore_selected(&mut self) {
        for p in self.selected_paths() {
            if let Err(e) = self.trash.restore(ops::name_of(&p)) {
                self.say(trf("Nie można przywrócić {}: {}", &[ops::name_of(&p), e.message()]), true);
                self.reload();
                return;
            }
        }
        self.reload();
        self.say(String::from(tr("Przywrócono.")), false);
    }

    fn start_rename(&mut self) {
        if let Some(&row) = self.selected.first() {
            let e = self.entry(row);
            self.dialog = Some(Dialog::Rename { path: e.path.clone(), name: e.name.clone() });
            self.focus_dialog = true;
        }
    }

    fn new_folder(&mut self) {
        self.dialog = Some(Dialog::NewFolder { name: ops::free_name(&self.dir, tr("Nowy folder")) });
        self.focus_dialog = true;
    }

    fn new_file(&mut self) {
        self.dialog = Some(Dialog::NewFile { name: ops::free_name(&self.dir, tr("Nowy plik.txt")) });
        self.focus_dialog = true;
    }

    fn finish_dialog(&mut self) {
        let Some(dialog) = self.dialog.take() else { return };
        let (result, name) = match &dialog {
            Dialog::Rename { path, name } => {
                let to = ops::join(&self.dir, name.trim());
                (if to == *path { Ok(()) } else if rt::fs::exists(&to) { Err(rt::fs::Error::Exists) } else { rt::fs::rename(path, &to) }, name.trim())
            }
            Dialog::NewFolder { name } => (rt::fs::mkdir(&ops::join(&self.dir, name.trim())), name.trim()),
            Dialog::NewFile { name } => {
                let path = ops::join(&self.dir, name.trim());
                (if rt::fs::exists(&path) { Err(rt::fs::Error::Exists) } else { rt::fs::write(&path, b"") }, name.trim())
            }
            Dialog::Delete { paths } => {
                let paths = paths.clone();
                self.delete(&paths);
                return;
            }
        };
        let name = String::from(name);
        if name.is_empty() || name.contains('/') {
            self.say(String::from(tr("Nieprawidłowa nazwa.")), true);
            self.dialog = Some(dialog);
            return;
        }
        match result {
            Ok(()) => {
                self.reload();
                if let Some(row) = self.shown.iter().position(|&i| self.all[i].name == name) {
                    self.select_only(row);
                }
                self.status = None;
            }
            Err(e) => {
                self.say(trf("{}: {}", &[&name, e.message()]), true);
                self.dialog = Some(dialog);
            }
        }
    }

    // ------------------------------------------------------------ input

    fn keys(&mut self, frame: &Frame, typing: bool) {
        for key in frame.keys {
            if (0xE0..=0xE7).contains(&key.usage) || !key.pressed {
                self.mods = key.mods;
                continue;
            }
            self.mods = key.mods;
            if self.dialog.is_some() || self.menu.is_some() {
                continue;
            }
            let ctrl = key.mods & MOD_CTRL != 0;
            let shift = key.mods & MOD_SHIFT != 0;
            let alt = key.mods & MOD_ALT != 0;
            if typing {
                if ctrl && key.usage == KEY_L {
                    self.path_edit = None;
                }
                continue;
            }
            match key.usage {
                KEY_A if ctrl => self.selected = (0..self.shown.len()).collect(),
                KEY_C if ctrl => self.copy(false),
                KEY_X if ctrl => self.copy(true),
                KEY_V if ctrl => self.paste(),
                KEY_H if ctrl => {
                    self.show_hidden = !self.show_hidden;
                    self.refilter();
                }
                KEY_L if ctrl => self.path_edit = Some(self.dir.clone()),
                KEY_N if ctrl && shift => self.new_folder(),
                KEY_LEFT if alt => self.go_back(),
                KEY_RIGHT if alt => self.go_forward(),
                KEY_UP if alt => self.go_up(),
                KEY_BACKSPACE => self.go_up(),
                KEY_F2 => self.start_rename(),
                KEY_F5 => self.reload(),
                KEY_DELETE if shift => {
                    let paths = self.selected_paths();
                    if !paths.is_empty() {
                        self.dialog = Some(Dialog::Delete { paths });
                    }
                }
                KEY_DELETE => self.trash_selected(),
                KEY_ENTER => {
                    if let Some(&row) = self.selected.first() {
                        self.open_row(row);
                    }
                }
                KEY_ESC => self.selected.clear(),
                KEY_DOWN | KEY_UP => self.step(key.usage == KEY_DOWN),
                _ => {}
            }
        }
    }

    fn step(&mut self, down: bool) {
        if self.shown.is_empty() {
            return;
        }
        let last = self.shown.len() - 1;
        let row = match self.selected.last() {
            Some(&r) if down => (r + 1).min(last),
            Some(&r) => r.saturating_sub(1),
            None => 0,
        };
        self.select_only(row);
        let top = row as i32 * ROW_H;
        let view = self.list_rect.h.max(ROW_H);
        if top < self.scroll {
            self.scroll = top;
        } else if top + ROW_H > self.scroll + view {
            self.scroll = top + ROW_H - view;
        }
    }

    fn menu_items(&self, kind: MenuKind) -> Vec<MenuItem> {
        let paste = MenuItem::new(tr("Wklej")).hint("Ctrl+V");
        let paste = if self.clip.is_some() && !self.in_trash() { paste } else { paste.disabled() };
        match kind {
            MenuKind::Selection if self.in_trash() => vec![
                MenuItem::new(tr("Przywróć")),
                MenuItem::separator(),
                MenuItem::new(tr("Usuń na zawsze")).hint("Delete"),
            ],
            MenuKind::Selection => vec![
                MenuItem::new(tr("Otwórz")).hint("Enter"),
                MenuItem::separator(),
                MenuItem::new(tr("Wytnij")).hint("Ctrl+X"),
                MenuItem::new(tr("Kopiuj")).hint("Ctrl+C"),
                paste,
                MenuItem::separator(),
                MenuItem::new(tr("Zmień nazwę")).hint("F2"),
                MenuItem::new(tr("Przenieś do kosza")).hint("Delete"),
                MenuItem::new(tr("Usuń na zawsze")).hint("Shift+Delete"),
            ],
            MenuKind::Background => vec![
                MenuItem::new(tr("Nowy folder")).hint("Ctrl+Shift+N"),
                MenuItem::new(tr("Nowy plik")),
                paste,
                MenuItem::separator(),
                MenuItem::new(tr("Pokaż ukryte pliki")).hint("Ctrl+H").checked(self.show_hidden),
                MenuItem::new(tr("Odśwież")).hint("F5"),
            ],
        }
    }

    fn menu_chosen(&mut self, kind: MenuKind, index: usize) {
        match (kind, self.in_trash(), index) {
            (MenuKind::Selection, true, 0) => self.restore_selected(),
            (MenuKind::Selection, true, 2) => self.trash_selected(),
            (MenuKind::Selection, false, 0) => {
                if let Some(&row) = self.selected.first() {
                    self.open_row(row);
                }
            }
            (MenuKind::Selection, false, 2) => self.copy(true),
            (MenuKind::Selection, false, 3) => self.copy(false),
            (MenuKind::Selection, false, 4) | (MenuKind::Background, _, 2) => self.paste(),
            (MenuKind::Selection, false, 6) => self.start_rename(),
            (MenuKind::Selection, false, 7) => self.trash_selected(),
            (MenuKind::Selection, false, 8) => {
                self.dialog = Some(Dialog::Delete { paths: self.selected_paths() });
            }
            (MenuKind::Background, _, 0) => self.new_folder(),
            (MenuKind::Background, _, 1) => self.new_file(),
            (MenuKind::Background, _, 4) => {
                self.show_hidden = !self.show_hidden;
                self.refilter();
            }
            (MenuKind::Background, _, 5) => self.reload(),
            _ => {}
        }
    }

    fn open_menu(&mut self, ui: &Ui, kind: MenuKind, screen: Rect) {
        let anchor = Rect::new(ui.input.x, ui.input.y, 0, 0);
        self.menu = Some((Menu::new(self.menu_items(kind), anchor, screen, ui.theme.metrics.font), kind));
    }

    // ------------------------------------------------------------- views

    fn toolbar(&mut self, ui: &mut Ui, area: Rect, blocked: bool) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        let mut row = Row::new(area.inset_x(12).centered(area.w - 24, 34), 6);
        let back = ui.icon_button(id("back"), row.next(34), Icon::ChevronLeft).clicked;
        let forward = ui.icon_button(id("forward"), row.next(34), Icon::ChevronRight).clicked;
        let up = ui.icon_button(id("up"), row.next(34), Icon::ChevronUp).clicked;
        let search = row.from_right(200);
        let hidden_label = if self.show_hidden { tr("Ukryj ukryte") } else { tr("Pokaż ukryte") };
        let hidden = ui.button(row.from_right(130), hidden_label);
        let path_rect = row.rest();
        if blocked {
            ui.canvas.fill_rounded(path_rect, ui.theme.metrics.radius_small, p.background);
            ui.text(path_rect.inset_x(10), &self.dir, 13, Weight::Regular, p.text, Align::Left);
            ui.canvas.fill_rounded(search, ui.theme.metrics.radius_small, p.background);
            let hint = if self.filter.is_empty() { tr("Szukaj w folderze") } else { &self.filter };
            ui.text(search.inset_x(10), hint, 13, Weight::Regular, p.text_dim, Align::Left);
            return;
        }
        if back {
            self.go_back();
        }
        if forward {
            self.go_forward();
        }
        if up {
            self.go_up();
        }
        if hidden {
            self.show_hidden = !self.show_hidden;
            self.refilter();
        }
        match &mut self.path_edit {
            Some(text) => {
                let field = id("path");
                if !ui.is_focused(field) {
                    ui.focus(field);
                }
                match ui.text_field(field, path_rect, text, "/") {
                    TextEdit::Submitted => {
                        let target = rt::fs::absolute(text.trim());
                        self.path_edit = None;
                        ui.clear_focus();
                        self.go(&target);
                    }
                    TextEdit::Cancelled => {
                        self.path_edit = None;
                        ui.clear_focus();
                    }
                    _ => {}
                }
            }
            None => {
                let r = ui.interact(id("path-view"), path_rect);
                ui.canvas.fill_rounded(path_rect, ui.theme.metrics.radius_small, if r.hovered { p.hover } else { p.background });
                ui.text(path_rect.inset_x(10), &self.dir, 13, Weight::Regular, p.text, Align::Left);
                if r.clicked {
                    self.path_edit = Some(self.dir.clone());
                }
            }
        }
        if ui.text_field(id("filter"), search, &mut self.filter, tr("Szukaj w folderze")) == TextEdit::Changed {
            self.refilter();
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, area: Rect, blocked: bool) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface_alt);
        let mut y = area.y + 12;
        ui.text(Rect::new(area.x + 16, y, area.w - 32, 18), tr("Miejsca"), 12, Weight::Bold, p.text_dim, Align::Left);
        y += 24;
        let mut target = None;
        let trash_dir = self.trash.files.clone();
        let entries: Vec<(&str, String, Icon)> = self
            .places
            .iter()
            .map(|pl| (pl.name, pl.path.clone(), pl.icon))
            .chain(core::iter::once(("Kosz", trash_dir, Icon::Trash)))
            .collect();
        for (i, (name, path, icon)) in entries.into_iter().enumerate() {
            let r = Rect::new(area.x + 8, y, area.w - 16, 32);
            y += 34;
            let resp = if blocked { Default::default() } else { ui.interact(child(id("place"), i), r) };
            let current = self.dir.trim_end_matches('/') == path.trim_end_matches('/') || (self.dir == "/" && path == "/");
            if current {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.accent.fade(60));
            } else if resp.hovered {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.hover);
            }
            draw_icon(ui.canvas, icon, Rect::new(r.x + 10, r.y + 8, 16, 16), if current { p.accent } else { p.text_dim });
            ui.text(Rect::new(r.x + 36, r.y, r.w - 40, r.h), tr(name), 13, Weight::Regular, p.text, Align::Left);
            if resp.clicked {
                target = Some(path);
            }
        }
        if let Some(path) = target {
            if self.trash.contains(&path) {
                let _ = ops::mkdir_all(&path);
            }
            self.go(&path);
        }
    }

    fn list(&mut self, ui: &mut Ui, area: Rect, blocked: bool, screen: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.background);
        let header = Rect::new(area.x, area.y, area.w, HEADER_H);
        let name_w = area.w - SIZE_W - TYPE_W - 24;
        ui.text(Rect::new(header.x + 44, header.y, name_w, header.h), tr("Nazwa"), 12, Weight::Bold, p.text_dim, Align::Left);
        ui.text(Rect::new(header.x + 12 + name_w, header.y, SIZE_W - 12, header.h), tr("Rozmiar"), 12, Weight::Bold, p.text_dim, Align::Right);
        ui.text(Rect::new(header.x + 24 + name_w + SIZE_W, header.y, TYPE_W, header.h), tr("Typ"), 12, Weight::Bold, p.text_dim, Align::Left);
        ui.canvas.fill_rect(Rect::new(area.x, header.bottom() - 1, area.w, 1), p.border);

        let body = Rect::new(area.x, header.bottom(), area.w, area.h - HEADER_H);
        self.list_rect = body;
        if let Some(message) = &self.error {
            ui.text(body, message, 14, Weight::Medium, p.text_dim, Align::Center);
            return;
        }
        let total = self.shown.len() as i32 * ROW_H;
        if !blocked && body.contains(ui.input.x, ui.input.y) {
            self.scroll -= ui.input.scroll * ROW_H * 2;
        }
        self.scroll = self.scroll.clamp(0, (total - body.h).max(0));
        let clip = ui.canvas.push_clip(body);
        let mut clicked_row = None;
        let mut menu_row = None;
        let mut open = None;
        let first = (self.scroll / ROW_H).max(0) as usize;
        let visible = (body.h / ROW_H + 2) as usize;
        for row in first..(first + visible).min(self.shown.len()) {
            let r = Rect::new(body.x + 6, body.y + row as i32 * ROW_H - self.scroll, body.w - 12, ROW_H - 2);
            let resp = if blocked { Default::default() } else { ui.interact(child(id("row"), row), r) };
            let selected = self.selected.contains(&row);
            if selected {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.accent.fade(70));
            } else if resp.hovered {
                ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, p.hover);
            }
            let e = self.entry(row);
            let k = kinds::kind(&e.name, e.is_dir);
            let cut = matches!(&self.clip, Some(Clip::Cut(paths)) if paths.contains(&e.path));
            let tint = if k == Kind::Folder { p.accent } else { p.text_dim };
            draw_icon(ui.canvas, kinds::icon(k), Rect::new(r.x + 10, r.y + (r.h - 18) / 2, 18, 18), if cut { tint.fade(90) } else { tint });
            let text = if cut || e.hidden() { p.text_dim } else { p.text };
            ui.text(Rect::new(r.x + 38, r.y, name_w - 32, r.h), &e.name, 13, Weight::Regular, text, Align::Left);
            let size = if e.is_dir { String::new() } else { ops::size_text(e.size) };
            ui.text(Rect::new(r.x + 6 + name_w, r.y, SIZE_W - 12, r.h), &size, 12, Weight::Regular, p.text_dim, Align::Right);
            let type_name = kinds::type_name(k, &e.name);
            ui.text(Rect::new(r.x + 18 + name_w + SIZE_W, r.y, TYPE_W, r.h), &type_name, 12, Weight::Regular, p.text_dim, Align::Left);
            if resp.double {
                open = Some(row);
            } else if resp.pressed {
                clicked_row = Some(row);
            }
            if resp.secondary {
                menu_row = Some(row);
            }
        }
        if self.shown.is_empty() {
            let message = if self.filter.is_empty() { tr("Ten folder jest pusty") } else { tr("Nic nie pasuje do wyszukiwania") };
            ui.text(body, message, 14, Weight::Regular, p.text_dim, Align::Center);
        }
        ui.canvas.restore_clip(clip);
        if blocked {
            return;
        }
        // the empty part of the list: clears the selection, offers the folder menu
        let empty = ui.interact(id("list-empty"), body);
        if let Some(row) = open {
            self.select_only(row);
            self.open_row(row);
        } else if let Some(row) = clicked_row {
            self.click_row(row);
        } else if empty.pressed {
            self.selected.clear();
        }
        if let Some(row) = menu_row {
            if !self.selected.contains(&row) {
                self.select_only(row);
            }
            self.open_menu(ui, MenuKind::Selection, screen);
        } else if empty.secondary {
            self.selected.clear();
            self.open_menu(ui, MenuKind::Background, screen);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui, area: Rect, blocked: bool) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        let mut row = Row::new(area.inset_x(12), 8);
        if self.in_trash() && !self.all.is_empty() {
            let empty = ui.button(row.from_right(140).centered(140, 22), tr("Opróżnij kosz"));
            if empty && !blocked {
                let paths = self.all.iter().map(|e| e.path.clone()).collect();
                self.dialog = Some(Dialog::Delete { paths });
            }
        }
        let text = match &self.status {
            Some((message, _)) => message.clone(),
            None => {
                let size: u64 = self.selected.iter().filter(|&&r| r < self.shown.len()).map(|&r| self.entry(r).size).sum();
                match self.selected.len() {
                    0 => trf("Elementów: {}", &[&format!("{}", self.shown.len())]),
                    n if size == 0 => trf("Zaznaczono {} z {}", &[&format!("{n}"), &format!("{}", self.shown.len())]),
                    n => trf("Zaznaczono {} z {} · {}", &[&format!("{n}"), &format!("{}", self.shown.len()), &ops::size_text(size)]),
                }
            }
        };
        let color = if self.status.as_ref().is_some_and(|s| s.1) { p.danger } else { p.text_dim };
        ui.text(row.rest(), &text, 12, Weight::Regular, color, Align::Left);
    }

    fn dialog(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.shadow.fade(120));
        let r = area.centered(420.min(area.w - 40), 170);
        ui.glass(r, ui.theme.metrics.radius);
        let inner = r.inset(20);
        let title = match &self.dialog {
            Some(Dialog::Rename { .. }) => String::from(tr("Zmień nazwę")),
            Some(Dialog::NewFolder { .. }) => String::from(tr("Nowy folder")),
            Some(Dialog::NewFile { .. }) => String::from(tr("Nowy plik")),
            Some(Dialog::Delete { paths }) => trf("Usunąć na zawsze ({})?", &[&format!("{}", paths.len())]),
            None => return,
        };
        ui.text(Rect::new(inner.x, inner.y, inner.w, 24), &title, 15, Weight::Bold, p.text, Align::Left);
        let field_rect = Rect::new(inner.x, inner.y + 40, inner.w, 34);
        let mut submit = false;
        let mut cancel = false;
        match &mut self.dialog {
            Some(Dialog::Rename { name, .. } | Dialog::NewFolder { name } | Dialog::NewFile { name }) => {
                let field = id("dialog-name");
                if self.focus_dialog {
                    // focused with the caret after the name
                    ui.clear_focus();
                    ui.state_focus(field);
                    self.focus_dialog = false;
                }
                match ui.text_field(field, field_rect, name, "") {
                    TextEdit::Submitted => submit = true,
                    TextEdit::Cancelled => cancel = true,
                    _ => {}
                }
            }
            Some(Dialog::Delete { paths }) => {
                let names: Vec<&str> = paths.iter().take(3).map(|p| ops::name_of(p)).collect();
                let more = if paths.len() > 3 { "…" } else { "" };
                let text = format!("{}{more}", names.join(", "));
                ui.text(field_rect, &text, 13, Weight::Regular, p.text_dim, Align::Left);
                ui.text(Rect::new(inner.x, field_rect.bottom(), inner.w, 18), tr("Tego nie da się cofnąć."), 12, Weight::Regular, p.danger, Align::Left);
            }
            None => {}
        }
        let mut buttons = Row::new(Rect::new(inner.x, inner.bottom() - 34, inner.w, 34), 8);
        let ok_label = if matches!(self.dialog, Some(Dialog::Delete { .. })) { tr("Usuń") } else { tr("OK") };
        if ui.primary(buttons.from_right(110), ok_label) {
            submit = true;
        }
        if ui.button(buttons.from_right(110), tr("Anuluj")) {
            cancel = true;
        }
        if cancel {
            self.dialog = None;
            ui.clear_focus();
        } else if submit {
            ui.clear_focus();
            self.finish_dialog();
            if self.dialog.is_some() {
                self.focus_dialog = true;
            }
        }
    }
}

impl App for Files {
    fn title(&self) -> String {
        let name = if self.in_trash() { tr("Kosz") } else { ops::name_of(&self.dir) };
        trf("{} — Pliki", &[name])
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
        let screen = Rect::new(0, 0, frame.screen.0, frame.screen.1);
        let typing = ui.has_focus();
        self.keys(frame, typing);
        if self.dialog.is_some() && frame.keys.iter().any(|k| k.pressed && k.usage == KEY_ESC) && !typing {
            self.dialog = None;
        }

        let mut menu_result = MenuResult::None;
        if let Some((menu, _)) = &mut self.menu {
            menu_result = menu.handle(ui.input);
        }
        let blocked = self.dialog.is_some() || self.menu.is_some();

        let toolbar = Rect::new(area.x, area.y, area.w, TOOLBAR_H);
        let status = Rect::new(area.x, area.bottom() - STATUS_H, area.w, STATUS_H);
        let sidebar = Rect::new(area.x, toolbar.bottom(), SIDEBAR_W, status.y - toolbar.bottom());
        let list = Rect::new(sidebar.right(), sidebar.y, area.w - SIDEBAR_W, sidebar.h);
        self.toolbar(ui, toolbar, blocked);
        self.sidebar(ui, sidebar, blocked);
        self.list(ui, list, blocked, screen);
        self.status_bar(ui, status, blocked);
        ui.canvas.fill_rect(Rect::new(area.x, toolbar.bottom() - 1, area.w, 1), ui.theme.palette.border);

        if let Some((menu, kind)) = &self.menu {
            let kind = *kind;
            menu.draw(ui);
            match menu_result {
                MenuResult::Chosen(i) => {
                    self.menu = None;
                    self.menu_chosen(kind, i);
                }
                MenuResult::Dismissed => self.menu = None,
                MenuResult::None => {}
            }
        }
        if self.dialog.is_some() {
            self.dialog(ui, area);
        }
        Control::Continue
    }

    fn tick(&mut self, _now_ms: u64) -> Control {
        self.launcher.reap();
        Control::Continue
    }

    fn idle_ms(&self) -> u64 {
        2000
    }
}

fn main() {
    let start = rt::env::args()
        .get(1)
        .map(|a| rt::fs::absolute(a))
        .or_else(|| rt::env::var("HOME").map(String::from))
        .unwrap_or_else(|| String::from("/"));
    let mut app = Files::new(&start);
    sys_app::run(&mut app, 980, 640);
}
