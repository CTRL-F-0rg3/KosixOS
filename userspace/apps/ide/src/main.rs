#![no_std]
#![no_main]

extern crate alloc;

mod buffer;
mod syntax;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use buffer::Buffer;
use sys_app::sys_widgets::{Row, Ui, child, id};
use sys_app::sys_widgets::icons::{Icon, draw_icon};
use sys_app::vise::text::measure;
use sys_app::vise::{Align, Rect, Weight};
use sys_app::wire::{MOD_CTRL, MOD_SHIFT};
use sys_app::{App, Control, Frame};

rt::entry!(main);

const TREE_W: i32 = 230;
const TAB_H: i32 = 34;
const TOOL_H: i32 = 44;
const OUTPUT_H: i32 = 170;
const FONT: u16 = 14;
const LINE_H: i32 = 20;
const GUTTER: i32 = 56;
const USAGE_S: u16 = 0x16;
const USAGE_W: u16 = 0x1A;
const USAGE_B: u16 = 0x05;

struct Node {
    path: String,
    name: String,
    depth: i32,
    dir: bool,
    open: bool,
}

enum Job {
    Idle,
    Running { pid: usize, log: String, title: String },
}

struct Ide {
    root: String,
    tree: Vec<Node>,
    tree_scroll: i32,
    files: Vec<Buffer>,
    active: usize,
    job: Job,
    output: String,
    status: String,
    char_w: i32,
}

fn list_dir(path: &str, depth: i32) -> Vec<Node> {
    let mut entries = rt::fs::read_dir(path).unwrap_or_default();
    entries.retain(|e| !e.name.starts_with('.') && e.name != "target");
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    entries.into_iter().map(|e| Node { path: format!("{}/{}", path.trim_end_matches('/'), e.name), name: e.name, depth, dir: e.is_dir, open: false }).collect()
}

fn build_command(dir: &str, file: Option<&str>) -> (String, String) {
    let has = |name: &str| rt::fs::read(&format!("{dir}/{name}")).is_ok();
    let name = file.and_then(|f| f.rsplit('/').next()).unwrap_or("");
    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
    if has("Cargo.toml") {
        (String::from("cargo build"), String::from("Budowanie (cargo)"))
    } else if has("Makefile") {
        (String::from("make"), String::from("Budowanie (make)"))
    } else if extension == "c" {
        (format!("tcc -run {name}"), String::from("Uruchamianie (tcc)"))
    } else if extension == "lua" {
        (format!("lua {name}"), String::from("Uruchamianie (lua)"))
    } else if extension == "sh" || extension == "ksh" {
        (format!("kosh {name}"), String::from("Uruchamianie (kosh)"))
    } else if has("main.c") {
        (String::from("tcc -run main.c"), String::from("Uruchamianie (tcc)"))
    } else if has("main.lua") {
        (String::from("lua main.lua"), String::from("Uruchamianie (lua)"))
    } else {
        (String::from("ls"), String::from("Zawartość katalogu"))
    }
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    out
}

impl Ide {
    fn new(root: &str) -> Ide {
        Ide {
            root: root.into(),
            tree: list_dir(root, 0),
            tree_scroll: 0,
            files: Vec::new(),
            active: 0,
            job: Job::Idle,
            output: String::new(),
            status: String::from("Ctrl+S zapisz · Ctrl+B zbuduj · Ctrl+W zamknij plik"),
            char_w: 0,
        }
    }

    fn toggle(&mut self, index: usize) {
        let node = &mut self.tree[index];
        if !node.dir {
            let path = node.path.clone();
            self.open_file(&path);
            return;
        }
        node.open = !node.open;
        let depth = node.depth;
        if node.open {
            let children = list_dir(&node.path.clone(), depth + 1);
            let at = index + 1;
            self.tree.splice(at..at, children);
        } else {
            let end = (index + 1..self.tree.len()).find(|&i| self.tree[i].depth <= depth).unwrap_or(self.tree.len());
            self.tree.drain(index + 1..end);
        }
    }

    fn open_file(&mut self, path: &str) {
        if let Some(i) = self.files.iter().position(|f| f.path == path) {
            self.active = i;
            return;
        }
        match Buffer::load(path) {
            Ok(buffer) => {
                self.files.push(buffer);
                self.active = self.files.len() - 1;
            }
            Err(e) => self.status = format!("Nie można otworzyć {path}: {e}"),
        }
    }

    fn save(&mut self) {
        let Some(file) = self.files.get_mut(self.active) else { return };
        self.status = match file.save() {
            Ok(()) => format!("Zapisano {}", file.path),
            Err(e) => format!("Błąd zapisu {}: {e}", file.path),
        };
    }

    fn build(&mut self) {
        if matches!(self.job, Job::Running { .. }) {
            return;
        }
        self.save();
        let file = self.files.get(self.active).map(|f| f.path.clone());
        let dir = file.as_deref().and_then(|f| f.rsplit_once('/').map(|(d, _)| String::from(d))).unwrap_or_else(|| self.root.clone());
        let (command, title) = build_command(&dir, file.as_deref());
        let _ = rt::fs::mkdir("/tmp");
        let log = format!("/tmp/aurola-{}.log", rt::sys::pid());
        let Ok(out) = rt::fs::File::create(&log) else {
            self.output = String::from("Nie można utworzyć pliku z wynikiem w /tmp");
            return;
        };
        let script = format!("cd {dir}; {command}");
        let image = rt::fs::read("/bin/kosh").unwrap_or_default();
        let env: Vec<String> = rt::env::block();
        let env: Vec<&str> = env.iter().map(String::as_str).collect();
        let fd = out.fd() as i32;
        match rt::proc::spawn(&image, &["/bin/kosh", "-c", &script], &env, Some([-1, fd, fd])) {
            Ok(pid) => {
                self.output = format!("$ {command}   (w {dir})\n");
                self.job = Job::Running { pid, log, title };
            }
            Err(e) => self.output = format!("Nie można uruchomić powłoki: {}", e.message()),
        }
    }

    fn poll_job(&mut self) -> bool {
        let Job::Running { pid, log, title } = &self.job else { return false };
        let text = strip_ansi(&rt::fs::read_to_string(log).unwrap_or_default());
        let header = self.output.lines().next().map(String::from).unwrap_or_default();
        let done = match rt::proc::wait(Some(*pid), true) {
            Ok(Some(exit)) => Some(exit.code),
            Ok(None) => None,
            Err(_) => Some(-1),
        };
        self.output = format!("{header}\n{text}");
        if let Some(code) = done {
            self.status = format!("{title}: {}", if code == 0 { String::from("zakończone powodzeniem") } else { format!("błąd (kod {code})") });
            let _ = rt::fs::remove(log);
            self.job = Job::Idle;
        }
        true
    }

    fn tree_panel(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        ui.text(Rect::new(area.x + 12, area.y + 8, area.w - 24, 22), &self.root.clone(), 12, Weight::Bold, p.text_dim, Align::Left);
        let list = Rect::new(area.x, area.y + 36, area.w, area.h - 36);
        self.tree_scroll = (self.tree_scroll + ui.input.scroll * LINE_H * 3).clamp(0, (self.tree.len() as i32 * 26 - list.h).max(0));
        let clip = ui.canvas.push_clip(list);
        let mut clicked = None;
        for (i, node) in self.tree.iter().enumerate() {
            let r = Rect::new(list.x + 4, list.y + i as i32 * 26 - self.tree_scroll, list.w - 8, 24);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let resp = ui.interact(child(id("tree"), i), r);
            let selected = self.files.get(self.active).is_some_and(|f| f.path == node.path);
            if selected || resp.hovered {
                ui.canvas.fill_rounded(r, 6, if selected { p.accent.fade(60) } else { p.hover });
            }
            let indent = r.x + 6 + node.depth * 14;
            if node.dir {
                let chevron = if node.open { Icon::ChevronDown } else { Icon::ChevronRight };
                draw_icon(ui.canvas, chevron, Rect::new(indent, r.y + 5, 14, 14), p.text_dim);
            }
            ui.text(Rect::new(indent + 18, r.y, r.w, r.h), &node.name, 13, if node.dir { Weight::Medium } else { Weight::Regular }, p.text, Align::Left);
            if resp.clicked {
                clicked = Some(i);
            }
        }
        ui.canvas.restore_clip(clip);
        if let Some(i) = clicked {
            self.toggle(i);
        }
    }

    fn tabs(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.background.darken(20));
        let mut row = Row::new(area.inset(4), 4);
        let mut close = None;
        for i in 0..self.files.len() {
            let file = &self.files[i];
            let label = format!("{}{}", file.name(), if file.dirty { " •" } else { "" });
            let r = row.next(measure(&label, 13, Weight::Medium) + 48);
            let resp = ui.interact(child(id("file.tab"), i), r);
            ui.canvas.fill_rounded(r, 6, if i == self.active { p.surface } else if resp.hovered { p.hover } else { p.background });
            ui.text(Rect::new(r.x + 10, r.y, r.w - 34, r.h), &label, 13, Weight::Medium, p.text, Align::Left);
            if ui.icon_button(child(id("file.close"), i), Rect::new(r.right() - 24, r.y + (r.h - 18) / 2, 18, 18), sys_app::sys_widgets::Icon::Close).clicked {
                close = Some(i);
            } else if resp.clicked {
                self.active = i;
            }
        }
        if let Some(i) = close {
            self.files.remove(i);
            self.active = self.active.min(self.files.len().saturating_sub(1));
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        let mut row = Row::new(area.inset(6), 6);
        if ui.button(row.next(96), "Zapisz") {
            self.save();
        }
        let running = matches!(self.job, Job::Running { .. });
        if ui.primary(row.next(150), if running { "Trwa…" } else { "Zbuduj i uruchom" }) {
            self.build();
        }
        if ui.button(row.next(110), "Odśwież pliki") {
            self.tree = list_dir(&self.root.clone(), 0);
        }
        let info = self.files.get(self.active).map(|f| format!("{} · wiersz {}, kolumna {} · {}", f.language.name(), f.line + 1, f.col + 1, f.path)).unwrap_or_default();
        ui.text(row.rest(), &info, 12, Weight::Regular, p.text_dim, Align::Right);
    }

    fn editor(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.background);
        let char_w = self.char_w;
        let Some(file) = self.files.get_mut(self.active) else {
            ui.text(area, "Wybierz plik z drzewa po lewej", 15, Weight::Regular, p.text_dim, Align::Center);
            return;
        };
        let resp = ui.interact(id("editor"), area);
        if resp.pressed {
            let line = ((ui.input.y - area.y) / LINE_H + file.scroll) as usize;
            let col = ((ui.input.x - area.x - GUTTER + char_w / 2) / char_w).max(0) as usize;
            file.place(line, col);
            ui.focus(id("editor"));
        }
        if resp.hovered {
            ui.set_cursor(sys_app::wire::CURSOR_TEXT);
        }
        let rows = (area.h / LINE_H).max(1);
        file.scroll = (file.scroll + ui.input.scroll * 3).clamp(0, (file.lines.len() as i32 - 1).max(0));
        if ui.is_focused(id("editor")) {
            for key in frame.keys {
                file.key(key, key.mods & MOD_SHIFT != 0);
            }
        }
        file.follow(rows);
        let clip = ui.canvas.push_clip(area);
        ui.canvas.fill_rect(Rect::new(area.x, area.y, GUTTER - 8, area.h), p.surface);
        for row in 0..rows {
            let index = (file.scroll + row) as usize;
            let Some(line) = file.lines.get(index) else { break };
            let y = area.y + row * LINE_H;
            if index == file.line {
                ui.canvas.fill_rect(Rect::new(area.x + GUTTER - 8, y, area.w, LINE_H), p.hover);
            }
            ui.text(Rect::new(area.x, y, GUTTER - 16, LINE_H), &format!("{}", index + 1), 12, Weight::Mono, p.text_dim, Align::Right);
            let mut x = area.x + GUTTER;
            for (token, kind) in syntax::tokens(line, file.language) {
                let color = syntax::color(kind, &ui.theme.palette);
                ui.canvas.text(x, y + 1, token, FONT, Weight::Mono, color);
                x += token.chars().count() as i32 * char_w;
            }
            if index == file.line && (frame.now_ms / 530) % 2 == 0 {
                let cx = area.x + GUTTER + file.col as i32 * char_w;
                ui.canvas.fill_rect(Rect::new(cx, y + 2, 2, LINE_H - 4), p.accent);
            }
        }
        ui.canvas.restore_clip(clip);
    }

    fn output_panel(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface.darken(15));
        ui.canvas.fill_rect(Rect::new(area.x, area.y, area.w, 1), p.border);
        ui.text(Rect::new(area.x + 10, area.y + 4, area.w, 20), "Wynik", 12, Weight::Bold, p.text_dim, Align::Left);
        let lines: Vec<&str> = self.output.lines().collect();
        let visible = ((area.h - 28) / 17).max(1) as usize;
        let start = lines.len().saturating_sub(visible);
        for (n, line) in lines[start..].iter().enumerate() {
            ui.text(Rect::new(area.x + 10, area.y + 26 + n as i32 * 17, area.w - 20, 17), line, 12, Weight::Mono, p.text, Align::Left);
        }
    }
}

impl App for Ide {
    fn title(&self) -> String {
        match self.files.get(self.active) {
            Some(f) => format!("{}{} — Aurola IDE", f.name(), if f.dirty { " •" } else { "" }),
            None => String::from("Aurola IDE"),
        }
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
        if self.char_w == 0 {
            self.char_w = measure("M", FONT, Weight::Mono).max(1);
        }
        for key in frame.keys {
            if key.mods & MOD_CTRL != 0 {
                match key.usage {
                    USAGE_S => self.save(),
                    USAGE_B => self.build(),
                    USAGE_W if !self.files.is_empty() => {
                        self.files.remove(self.active);
                        self.active = self.active.min(self.files.len().saturating_sub(1));
                    }
                    _ => {}
                }
            }
        }
        self.tree_panel(ui, Rect::new(area.x, area.y, TREE_W, area.h - 24));
        let main = Rect::new(area.x + TREE_W, area.y, area.w - TREE_W, area.h - 24);
        self.toolbar(ui, Rect::new(main.x, main.y, main.w, TOOL_H));
        self.tabs(ui, Rect::new(main.x, main.y + TOOL_H, main.w, TAB_H));
        let editor = Rect::new(main.x, main.y + TOOL_H + TAB_H, main.w, main.h - TOOL_H - TAB_H - OUTPUT_H);
        self.editor(ui, editor, frame);
        self.output_panel(ui, Rect::new(main.x, editor.bottom(), main.w, OUTPUT_H));
        let p = ui.theme.palette;
        ui.canvas.fill_rect(Rect::new(area.x, area.bottom() - 24, area.w, 24), p.accent.darken(30));
        ui.text(Rect::new(area.x + 10, area.bottom() - 24, area.w - 20, 24), &self.status.clone(), 12, Weight::Medium, p.on_accent, Align::Left);
        Control::Continue
    }

    fn tick(&mut self, _now: u64) -> Control {
        self.poll_job();
        Control::Redraw
    }

    fn idle_ms(&self) -> u64 {
        530
    }
}

fn main() {
    let arg = rt::env::args().get(1).map(|a| rt::fs::absolute(a));
    let home = || rt::env::var("HOME").map(String::from).unwrap_or_else(|| String::from("/"));
    // a file opens in the editor, with its folder as the project tree
    let file = arg.clone().filter(|a| rt::fs::stat(a).is_ok_and(|s| !s.is_dir()));
    let root = match &file {
        Some(f) => f.rsplit_once('/').map(|(d, _)| if d.is_empty() { String::from("/") } else { String::from(d) }).unwrap_or_else(home),
        None => arg.unwrap_or_else(home),
    };
    let mut app = Ide::new(&root);
    if let Some(f) = file {
        app.open_file(&f);
    }
    sys_app::run(&mut app, 1200, 780);
}
