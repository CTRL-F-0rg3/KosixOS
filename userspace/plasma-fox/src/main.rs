mod engine;
mod keys;

use std::time::Instant;

use engine::{Engine, Pointer, Tab};
use sys_app::sys_widgets::icons::Icon;
use sys_app::sys_widgets::{Row, TextEdit, Ui, child, id};
use sys_app::vise::{Align, Canvas, Color, Rect, Weight};
use sys_app::wire::MOD_CTRL;
use sys_app::{App, Control, Frame};

const TAB_BAR: i32 = 38;
const TOOL_BAR: i32 = 46;
const CHROME: i32 = TAB_BAR + TOOL_BAR;
const TAB_WIDTH: i32 = 220;
const HOME: &str = "file:///usr/share/plasma-fox/start.html";
const SEARCH: &str = "https://html.duckduckgo.com/html/?q=";
const SCROLL_STEP: f64 = 60.0;
const USAGE_L: u16 = 0x0F;
const USAGE_T: u16 = 0x17;
const USAGE_W: u16 = 0x1A;
const USAGE_R: u16 = 0x15;
const BUTTON_LEFT: u8 = 0;

struct Browser {
    engine: Option<Engine>,
    error: Option<String>,
    tabs: Vec<Tab>,
    active: usize,
    address: String,
    editing: bool,
    address_focused: bool,
    page: Vec<u32>,
    page_size: (u32, u32),
    page_rect: Rect,
    held: bool,
    last_pointer: (i32, i32),
    started: Instant,
}

fn resolve(input: &str) -> String {
    let text = input.trim();
    let has_scheme = ["http://", "https://", "file://", "about:", "data:"].iter().any(|s| text.starts_with(s));
    if has_scheme {
        text.to_string()
    } else if !text.contains(' ') && (text.contains('.') || text.starts_with("localhost")) {
        format!("https://{text}")
    } else {
        let query: String = text.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect();
        format!("{SEARCH}{query}")
    }
}

impl Browser {
    fn new(width: i32, height: i32) -> Browser {
        let (engine, error) = match Engine::new(width as u32, (height - CHROME) as u32) {
            Ok(e) => (Some(e), None),
            Err(e) => (None, Some(e)),
        };
        let mut browser = Browser {
            engine,
            error,
            tabs: Vec::new(),
            active: 0,
            address: String::new(),
            editing: false,
            address_focused: false,
            page: Vec::new(),
            page_size: (0, 0),
            page_rect: Rect::default(),
            held: false,
            last_pointer: (0, 0),
            started: Instant::now(),
        };
        let first = std::env::args().nth(1).map(|a| resolve(&a)).unwrap_or_else(|| HOME.to_string());
        browser.new_tab(&first);
        browser
    }

    fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn new_tab(&mut self, url: &str) {
        let Some(engine) = &self.engine else { return };
        if let Some(tab) = engine.open(url) {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
            self.address = url.to_string();
        }
    }

    fn close_tab(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.tabs.remove(index);
        }
        if self.tabs.is_empty() {
            return false;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        self.sync_address();
        true
    }

    fn sync_address(&mut self) {
        if !self.editing {
            self.address = self.tab().map(Tab::url).unwrap_or_default();
        }
    }

    fn navigate(&mut self, input: &str) {
        let url = resolve(input);
        match (self.tab(), url::Url::parse(&url)) {
            (Some(tab), Ok(parsed)) => tab.view.load(parsed),
            (None, _) => self.new_tab(&url),
            _ => {}
        }
        self.address = url;
        self.editing = false;
    }

    fn repaint(&mut self) {
        if let (Some(engine), Some(tab)) = (&self.engine, self.tabs.get(self.active)) {
            self.page_size = engine.capture(tab, &mut self.page);
        }
    }

    fn tab_strip(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.background.darken(25));
        let mut row = Row::new(Rect::new(area.x + 8, area.y + 6, area.w - 16, area.h - 6), 4);
        let mut close = None;
        for i in 0..self.tabs.len() {
            let r = row.next(TAB_WIDTH);
            let resp = ui.interact(child(id("tab"), i), r);
            let face = if i == self.active { p.surface } else if resp.hovered { p.hover } else { p.background.darken(10) };
            ui.canvas.fill_rounded(r, sys_app::vise::Radii::top(10), face);
            let tab = &self.tabs[i];
            let mark = if tab.loading() { "◌ " } else { "" };
            ui.text(Rect::new(r.x + 12, r.y, r.w - 44, r.h), &format!("{mark}{}", tab.title()), 13, Weight::Medium, p.text, Align::Left);
            let x = Rect::new(r.right() - 28, r.y + (r.h - 20) / 2, 20, 20);
            if ui.icon_button(child(id("tab.close"), i), x, Icon::Close).clicked {
                close = Some(i);
            } else if resp.clicked {
                self.active = i;
                self.editing = false;
                self.sync_address();
            }
        }
        let plus = row.next(30).centered(26, 26);
        if ui.icon_button(id("tab.new"), plus, Icon::Plus).clicked {
            self.new_tab(HOME);
        }
        match close {
            Some(i) => self.close_tab(i),
            None => true,
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        ui.canvas.fill_rect(Rect::new(area.x, area.bottom() - 1, area.w, 1), p.border);
        let mut row = Row::new(area.inset(7), 6);
        let (back, forward) = self.tab().map_or((false, false), |t| (t.view.can_go_back(), t.view.can_go_forward()));
        if ui.icon_button(id("back"), row.next(32), Icon::ChevronLeft).clicked && back {
            self.tab().map(|t| t.view.go_back(1));
        }
        if ui.icon_button(id("forward"), row.next(32), Icon::ChevronRight).clicked && forward {
            self.tab().map(|t| t.view.go_forward(1));
        }
        if ui.icon_button(id("reload"), row.next(32), Icon::Clock).clicked {
            self.tab().map(|t| t.view.reload());
        }
        if ui.icon_button(id("home"), row.next(32), Icon::Home).clicked {
            self.navigate(HOME);
        }
        let field = row.rest();
        let focused = ui.is_focused(id("address")) || (ui.input.pressed && field.contains(ui.input.x, ui.input.y));
        if focused && !self.address_focused {
            self.address.clear();
            self.editing = true;
        }
        if !focused && self.address_focused {
            self.editing = false;
            self.sync_address();
        }
        self.address_focused = focused;
        let before = self.address.clone();
        match ui.text_field(id("address"), field, &mut self.address, "Wpisz adres albo szukaj w sieci") {
            TextEdit::Submitted => {
                let target = self.address.clone();
                self.navigate(&target);
                ui.clear_focus();
            }
            TextEdit::Cancelled => {
                self.editing = false;
                self.sync_address();
            }
            TextEdit::Changed => self.editing = true,
            TextEdit::None => self.editing |= before != self.address,
        }
    }

    fn page_input(&mut self, ui: &mut Ui, frame: &Frame) {
        let (Some(engine), Some(tab)) = (&self.engine, self.tabs.get(self.active)) else { return };
        let input = ui.input;
        let r = self.page_rect;
        let inside = r.contains(input.x, input.y);
        let (x, y) = ((input.x - r.x) as f32, (input.y - r.y) as f32);
        if (inside || self.held) && (input.x, input.y) != self.last_pointer {
            engine.pointer(tab, Pointer::Move(x, y));
            self.last_pointer = (input.x, input.y);
        }
        if inside && input.pressed {
            engine.pointer(tab, Pointer::Down(x, y, input.button));
            self.held = true;
        }
        if self.held && input.released {
            engine.pointer(tab, Pointer::Up(x, y, BUTTON_LEFT.max(input.button)));
            self.held = false;
        }
        if inside && input.scroll != 0 {
            engine.pointer(tab, Pointer::Scroll(x, y, -input.scroll as f64 * SCROLL_STEP));
        }
        if inside {
            ui.set_cursor(Engine::cursor(tab));
        }
        if !ui.has_focus() {
            for key in frame.keys {
                if key.mods & MOD_CTRL == 0 {
                    if let Some(k) = keys::translate(key) {
                        engine.key(tab, k);
                    }
                }
            }
        }
    }

    fn shortcuts(&mut self, ui: &mut Ui, frame: &Frame) -> bool {
        for key in frame.keys {
            if key.mods & MOD_CTRL == 0 {
                continue;
            }
            match key.usage {
                USAGE_T => self.new_tab(HOME),
                USAGE_W => {
                    if !self.close_tab(self.active) {
                        return false;
                    }
                }
                USAGE_R => {
                    self.tab().map(|t| t.view.reload());
                }
                USAGE_L => ui.focus(id("address")),
                _ => {}
            }
        }
        true
    }

    fn draw_page(&self, canvas: &mut Canvas, area: Rect) {
        let (w, h) = self.page_size;
        if w == 0 || self.page.len() < (w * h) as usize {
            canvas.fill_rect(area, Color::WHITE);
            return;
        }
        let rect = Rect::new(area.x, area.y, (w as i32).min(area.w), (h as i32).min(area.h));
        canvas.blit_raw(&self.page, w as usize, Rect::new(rect.x, rect.y, w as i32, h as i32).intersect(&area));
    }
}

impl App for Browser {
    fn title(&self) -> String {
        match self.tab() {
            Some(tab) => format!("{} — Plasma Fox", tab.title()),
            None => "Plasma Fox".into(),
        }
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
        let page = Rect::new(area.x, area.y + CHROME, area.w, area.h - CHROME);
        if page != self.page_rect {
            self.page_rect = page;
            if let Some(engine) = &mut self.engine {
                engine.resize(&self.tabs, page.w as u32, page.h as u32);
            }
        }
        if !self.shortcuts(ui, frame) || !self.tab_strip(ui, Rect::new(area.x, area.y, area.w, TAB_BAR)) {
            return Control::Quit;
        }
        self.toolbar(ui, Rect::new(area.x, area.y + TAB_BAR, area.w, TOOL_BAR));
        match &self.error {
            Some(error) => {
                let p = ui.theme.palette;
                ui.canvas.fill_rect(page, p.background);
                let msg = page.centered(page.w.min(640), 120);
                ui.text(Rect::new(msg.x, msg.y, msg.w, 30), "Silnik Servo nie wystartował", 18, Weight::Bold, p.text, Align::Center);
                ui.text(Rect::new(msg.x, msg.y + 40, msg.w, 60), error, 13, Weight::Regular, p.text_dim, Align::Center);
            }
            None => {
                self.page_input(ui, frame);
                self.draw_page(ui.canvas, page);
            }
        }
        let loading = self.tab().is_some_and(Tab::loading);
        if loading {
            let t = (self.started.elapsed().as_millis() % 1200) as i32;
            let bar = Rect::new(page.x + (page.w + 200) * t / 1200 - 200, page.y, 200, 3);
            ui.canvas.fill_rect(bar.intersect(&page), ui.theme.palette.accent);
        }
        self.sync_address();
        if loading { Control::Redraw } else { Control::Continue }
    }

    fn tick(&mut self, _now: u64) -> Control {
        let fresh = self.engine.as_ref().is_some_and(Engine::pump);
        if fresh {
            self.repaint();
            return Control::Redraw;
        }
        Control::Continue
    }

    fn idle_ms(&self) -> u64 {
        8
    }
}

const GL_DEFAULTS: [(&str, &str); 4] = [("XDG_RUNTIME_DIR", "/tmp"), ("EGL_PLATFORM", "surfaceless"), ("LIBGL_ALWAYS_SOFTWARE", "1"), ("GALLIUM_DRIVER", "llvmpipe")];

fn main() {
    for (name, value) in GL_DEFAULTS {
        if std::env::var_os(name).is_none() {
            unsafe { std::env::set_var(name, value) };
        }
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    if !sys_app::load_fonts() {
        eprintln!("plasma-fox: brak czcionek systemowych");
    }
    let (w, h) = (1180, 780);
    let Some(window) = sys_app::Window::open("Plasma Fox", w, h, (480, 320)) else {
        eprintln!("plasma-fox: brak połączenia z kompozytorem loom");
        std::process::exit(1);
    };
    let mut browser = Browser::new(w, h);
    window.run(&mut browser);
}
