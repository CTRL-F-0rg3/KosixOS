mod engine;
mod keys;

use std::time::Duration;

use eframe::egui::{self, Align2, Button, Color32, Event, FontId, Icon, Id, Key, Modifiers, PointerButton, Pos2, Rect, RichText, Sense, Stroke, TextEdit, TextureHandle, Vec2, ViewportCommand, pos2, vec2};
use engine::{Engine, Pointer};
use servo::{KeyState, MouseButton, WebView, WebViewId};

const SEARCH: &str = "https://html.duckduckgo.com/html/?q=";
const SCROLL_STEP: f32 = 60.0;
const TAB_WIDTH: f32 = 220.0;
const TAB_HEIGHT: f32 = 32.0;
const HISTORY_KEY: &str = "history";
const HISTORY_MAX: usize = 60;
const TILES: usize = 8;
const TILE: Vec2 = Vec2 { x: 148.0, y: 104.0 };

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

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host)
}

/// A tab without a view shows the new tab page.
struct Tab {
    view: Option<WebView>,
}

impl Tab {
    fn title(&self) -> String {
        self.view.as_ref().map_or_else(|| "Nowa karta".into(), engine::title_of)
    }

    fn url(&self) -> String {
        self.view.as_ref().map(engine::url_of).unwrap_or_default()
    }

    fn loading(&self) -> bool {
        self.view.as_ref().is_some_and(engine::is_loading)
    }
}

struct Visit {
    url: String,
    title: String,
}

struct Browser {
    ctx: egui::Context,
    engine: Result<Engine, String>,
    tabs: Vec<Tab>,
    active: usize,
    address: String,
    query: String,
    page: Option<TextureHandle>,
    held: Option<MouseButton>,
    history: Vec<Visit>,
}

impl Browser {
    fn new(cc: &eframe::CreationContext<'_>) -> Browser {
        let text = cc.storage.and_then(|s| s.get_string(HISTORY_KEY)).unwrap_or_default();
        let history = text.lines().filter_map(|l| l.split_once('\t')).map(|(url, title)| Visit { url: url.into(), title: title.into() }).collect();
        let mut browser = Browser { ctx: cc.egui_ctx.clone(), engine: Engine::new(1180, 700), tabs: Vec::new(), active: 0, address: String::new(), query: String::new(), page: None, held: None, history };
        match std::env::args().nth(1) {
            Some(arg) => {
                browser.new_tab();
                browser.go(&cc.egui_ctx, &arg);
            }
            None => browser.new_tab(),
        }
        browser
    }

    fn view(&self) -> Option<&WebView> {
        self.tabs.get(self.active)?.view.as_ref()
    }

    fn new_tab(&mut self) {
        self.tabs.push(Tab { view: None });
        self.select(self.tabs.len() - 1);
    }

    fn select(&mut self, index: usize) {
        self.active = index.min(self.tabs.len().saturating_sub(1));
        self.address = self.tabs.get(self.active).map(Tab::url).unwrap_or_default();
        self.held = None;
        if let Ok(engine) = &self.engine {
            let active = self.view().map(WebView::id);
            engine.activate(self.tabs.iter().filter_map(|t| t.view.as_ref()), active);
        }
        self.capture();
    }

    /// Removes tab `index`; false when it was the last one.
    fn close(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return true;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            return false;
        }
        let next = if index < self.active || self.active >= self.tabs.len() { self.active.saturating_sub(1) } else { self.active };
        self.select(next);
        true
    }

    fn go(&mut self, ctx: &egui::Context, input: &str) {
        let url = resolve(input);
        let Ok(parsed) = url::Url::parse(&url) else { return };
        match self.view() {
            Some(view) => view.load(parsed),
            None => {
                let Ok(engine) = &self.engine else { return };
                let Some(view) = engine.open(&url) else { return };
                self.tabs[self.active].view = Some(view);
                self.select(self.active);
            }
        }
        self.address = url;
        ctx.memory_mut(|m| m.surrender_focus(Id::new("address")));
    }

    fn capture(&mut self) {
        let (Ok(engine), Some(view)) = (&self.engine, self.view()) else { return };
        let Some(image) = engine.capture(view) else { return };
        match &mut self.page {
            Some(texture) => texture.set_vise(image),
            None => self.page = Some(self.ctx.load_vise_texture("page", image)),
        }
    }

    fn remember(&mut self, url: String, title: String) {
        self.history.retain(|v| v.url != url);
        self.history.insert(0, Visit { url, title: title.replace(['\t', '\n'], " ") });
        self.history.truncate(HISTORY_MAX);
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::CTRL, Key::T) {
            self.new_tab();
            ctx.memory_mut(|m| m.request_focus(Id::new("query")));
        }
        if pressed(Modifiers::CTRL, Key::W) && !self.close(self.active) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if pressed(Modifiers::CTRL, Key::Tab) && !self.tabs.is_empty() {
            self.select((self.active + 1) % self.tabs.len());
        }
        if pressed(Modifiers::CTRL, Key::L) {
            ctx.memory_mut(|m| m.request_focus(Id::new("address")));
        }
        if pressed(Modifiers::CTRL, Key::R) || pressed(Modifiers::NONE, Key::F5) {
            self.view().map(WebView::reload);
        }
        if pressed(Modifiers::ALT, Key::ArrowLeft) {
            self.view().filter(|v| v.can_go_back()).map(|v| v.go_back(1));
        }
        if pressed(Modifiers::ALT, Key::ArrowRight) {
            self.view().filter(|v| v.can_go_forward()).map(|v| v.go_forward(1));
        }
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) -> bool {
        let n = self.tabs.len() as f32;
        let width = ((ui.available_width() - 44.0) / n).clamp(72.0, TAB_WIDTH);
        let mut select = None;
        let mut close = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, tab) in self.tabs.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(width, TAB_HEIGHT), Sense::click());
                let id = response.id;
                let v = ui.visuals().clone();
                let active = i == self.active;
                let fill = if active { v.panel_fill } else if response.hovered() { v.widgets.hovered.weak_bg_fill } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(rect, 8.0, fill);
                let close_rect = Rect::from_center_size(pos2(rect.max.x - 16.0, rect.center().y), Vec2::splat(20.0));
                let close_resp = ui.interact(close_rect, id.with("close"), Sense::click());
                let mut text_x = rect.min.x + 12.0;
                if tab.loading() {
                    let t = ui.input(|i| i.time) as f32 * 6.0;
                    let c = pos2(text_x + 5.0, rect.center().y);
                    ui.painter().circle_stroke(c, 5.0, Stroke::new(1.5, v.weak_text_color()));
                    ui.painter().circle_filled(c + vec2(t.cos(), t.sin()) * 5.0, 2.0, v.accent);
                    text_x += 18.0;
                }
                let text_rect = Rect::from_min_max(pos2(text_x, rect.min.y), pos2(close_rect.min.x - 4.0, rect.max.y));
                let color = if active { v.strong_text_color() } else { v.text_color() };
                ui.painter().with_clip_rect(text_rect).text(pos2(text_x, rect.center().y), Align2::LEFT_CENTER, tab.title(), FontId::proportional(13.0), color);
                if active || response.hovered() || close_resp.hovered() {
                    if close_resp.hovered() {
                        ui.painter().rect_filled(close_rect, 5.0, v.widgets.active.weak_bg_fill);
                    }
                    ui.painter().icon(Icon::Close, close_rect.shrink(4.0), v.text_color());
                }
                if close_resp.clicked() || response.middle_clicked() {
                    close = Some(i);
                } else if response.clicked() {
                    select = Some(i);
                }
            }
            if ui.add(Button::icon(Icon::Plus).frame(false)).on_hover_text("Nowa karta (Ctrl+T)").clicked() {
                select = Some(usize::MAX);
            }
        });
        match (select, close) {
            (_, Some(i)) => return self.close(i),
            (Some(usize::MAX), _) => {
                self.new_tab();
                ui.memory_mut(|m| m.request_focus(Id::new("query")));
            }
            (Some(i), _) => self.select(i),
            _ => {}
        }
        true
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let (back, forward) = self.view().map_or((false, false), |v| (v.can_go_back(), v.can_go_forward()));
        ui.horizontal(|ui| {
            if ui.add_enabled(back, Button::icon(Icon::ChevronLeft).frame(false)).on_hover_text("Wstecz (Alt+←)").clicked() {
                self.view().map(|v| v.go_back(1));
            }
            if ui.add_enabled(forward, Button::icon(Icon::ChevronRight).frame(false)).on_hover_text("Dalej (Alt+→)").clicked() {
                self.view().map(|v| v.go_forward(1));
            }
            let has_view = self.view().is_some();
            if ui.add_enabled(has_view, Button::icon(Icon::Refresh).frame(false)).on_hover_text("Odśwież (Ctrl+R)").clicked() {
                self.view().map(WebView::reload);
            }
            let id = Id::new("address");
            let editing = ui.memory(|m| m.has_focus(id));
            if !editing {
                self.address = self.tabs.get(self.active).map(Tab::url).unwrap_or_default();
            }
            let out = TextEdit::singleline(&mut self.address).id(id).hint_text("Szukaj albo wpisz adres").desired_width(ui.available_width()).show(ui);
            if out.response.gained_focus() {
                let mut state = out.state;
                let end = egui::text_edit::CCursor::new(self.address.chars().count());
                state.cursor.set_char_range(Some(egui::text_edit::CCursorRange::two(egui::text_edit::CCursor::new(0), end)));
                state.store(ui.ctx(), id);
            }
            if out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.address.trim().is_empty() {
                let target = self.address.clone();
                self.go(ui.ctx(), &target);
            }
        });
    }

    fn new_tab_page(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let v = ui.visuals().clone();
        ui.painter().rect_filled(rect, 0.0, v.panel_fill);
        let column = 4.min(self.history.len().max(1)) as f32;
        let width = (TILE.x + 12.0) * column - 12.0;
        let width = width.max(520.0).min(rect.width() - 48.0);
        let top = rect.min.y + (rect.height() * 0.24).min(180.0);
        let column_rect = Rect::from_min_size(pos2(rect.center().x - width / 2.0, top), vec2(width, rect.max.y - top));
        let mut ui = ui.new_child(column_rect, egui::Layout::top_down(egui::Align::Min));
        ui.label(RichText::new("Plasma Fox").size(26.0).strong());
        ui.add_space(14.0);
        let query = TextEdit::singleline(&mut self.query).id(Id::new("query")).hint_text("Szukaj w sieci albo wpisz adres").desired_width(width).margin(egui::Margin::symmetric(14.0, 10.0)).show(&mut ui);
        if query.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.query.trim().is_empty() {
            let target = std::mem::take(&mut self.query);
            self.go(ui.ctx(), &target);
            return;
        }
        ui.add_space(32.0);
        if self.history.is_empty() {
            ui.label(RichText::new("Tu pojawią się ostatnio odwiedzone strony.").color(v.weak_text_color()));
            return;
        }
        ui.label(RichText::new("Ostatnio odwiedzone").color(v.weak_text_color()));
        ui.add_space(8.0);
        let per_row = ((width + 12.0) / (TILE.x + 12.0)).floor().max(1.0) as usize;
        let shown = self.history.len().min(TILES);
        let rows = shown.div_ceil(per_row);
        let (area, _) = ui.allocate_exact_size(vec2(width, rows as f32 * (TILE.y + 12.0)), Sense::hover());
        let mut open = None;
        for (i, visit) in self.history.iter().take(shown).enumerate() {
            let min = area.min + vec2((i % per_row) as f32 * (TILE.x + 12.0), (i / per_row) as f32 * (TILE.y + 12.0));
            let r = Rect::from_min_size(min, TILE);
            let resp = ui.interact(r, Id::new(("tile", i)), Sense::click());
            let fill = if resp.hovered() { v.widgets.hovered.weak_bg_fill } else { v.faint_bg_color };
            ui.painter().rect_filled(r, 12.0, fill);
            let host = host_of(&visit.url);
            let letter = host.chars().next().unwrap_or('?').to_uppercase().to_string();
            let hue = host.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
            let badge = egui::Hsva::new(hue as f32 / 360.0, 0.45, 0.75, 1.0);
            let center = pos2(r.center().x, r.min.y + 32.0);
            ui.painter().circle_filled(center, 17.0, Color32::from(badge));
            ui.painter().text(center, Align2::CENTER_CENTER, letter, FontId::proportional(16.0), Color32::WHITE);
            let clip = ui.painter().with_clip_rect(r.shrink(8.0));
            clip.text(pos2(r.center().x, r.min.y + 66.0), Align2::CENTER_CENTER, &visit.title, FontId::proportional(12.5), v.strong_text_color());
            clip.text(pos2(r.center().x, r.min.y + 85.0), Align2::CENTER_CENTER, host, FontId::proportional(11.5), v.weak_text_color());
            if resp.clicked() {
                open = Some(visit.url.clone());
            }
            resp.on_hover_text(&visit.url);
        }
        if let Some(url) = open {
            self.go(ui.ctx(), &url);
        }
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let response = ui.interact(rect, Id::new("page"), Sense::click_and_drag());
        let size = (rect.width() as u32, rect.height() as u32);
        if let Ok(engine) = &mut self.engine
            && size.0 > 0
            && size.1 > 0
        {
            let views: Vec<WebView> = self.tabs.iter().filter_map(|t| t.view.clone()).collect();
            engine.resize(views.iter(), size.0, size.1);
        }
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        if let Some(texture) = &self.page {
            painter.image(texture.id(), Rect::from_min_size(rect.min, texture.size_vec2()), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        if self.tabs[self.active].loading() {
            let t = (ui.input(|i| i.time) % 1.2 / 1.2) as f32;
            let x = rect.min.x + (rect.width() + 200.0) * t - 200.0;
            painter.rect_filled(Rect::from_min_size(pos2(x, rect.min.y), vec2(200.0, 3.0)), 0.0, ui.visuals().accent);
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        let (Ok(engine), Some(view)) = (&self.engine, self.view().cloned()) else { return };
        let view = &view;
        if response.hovered() {
            ui.ctx().set_cursor_icon(Engine::cursor(view));
        }
        let focused = response.has_focus();
        let local = |p: Pos2| (p.x - rect.min.x, p.y - rect.min.y);
        let mut focus = false;
        for event in ui.input(|i| i.events.clone()) {
            match event {
                Event::PointerMoved(p) if rect.contains(p) || self.held.is_some() => {
                    let (x, y) = local(p);
                    engine.pointer(view, Pointer::Move(x, y));
                }
                Event::PointerButton { pos, button, pressed: true, .. } if response.hovered() && rect.contains(pos) => {
                    let (x, y) = local(pos);
                    let b = mouse_button(button);
                    engine.pointer(view, Pointer::Down(x, y, b));
                    self.held = Some(b);
                    focus = true;
                }
                Event::PointerButton { pos, pressed: false, .. } => {
                    if let Some(b) = self.held.take() {
                        let (x, y) = local(pos);
                        engine.pointer(view, Pointer::Up(x, y, b));
                    }
                }
                Event::MouseWheel { delta, .. } if response.hovered() => {
                    let p = ui.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
                    let (x, y) = local(p);
                    engine.pointer(view, Pointer::Scroll(x, y, (delta.x * SCROLL_STEP) as f64, (delta.y * SCROLL_STEP) as f64));
                }
                Event::Key { key, pressed, repeat, modifiers, .. } if focused => {
                    let mapped = keys::named(key).or_else(|| keys::letter(key).filter(|_| modifiers.ctrl));
                    if let Some(k) = mapped {
                        let state = if pressed { KeyState::Down } else { KeyState::Up };
                        engine.key(view, k, state, keys::modifiers(modifiers), repeat);
                    }
                }
                Event::Text(text) if focused => {
                    let modifiers = keys::modifiers(ui.input(|i| i.modifiers));
                    for c in text.chars() {
                        let k = servo::Key::Character(c.to_string());
                        engine.key(view, k.clone(), KeyState::Down, modifiers, false);
                        engine.key(view, k, KeyState::Up, modifiers, false);
                    }
                }
                _ => {}
            }
        }
        if focus {
            response.request_focus();
        }
    }

    /// Applies what the engine reported: new frames, pop-ups, closed views, visits.
    fn pump(&mut self, ctx: &egui::Context) {
        let Ok(engine) = &self.engine else { return };
        let events = engine.pump();
        for (opener, view) in events.opened {
            let at = self.position(opener).map_or(self.tabs.len(), |i| i + 1);
            self.tabs.insert(at, Tab { view: Some(view) });
            self.select(at);
            ctx.request_repaint();
        }
        for id in events.closed {
            if let Some(i) = self.position(id)
                && !self.close(i)
            {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
        for (url, title) in events.visited {
            self.remember(url, title);
        }
        if events.frame {
            self.capture();
            ctx.request_repaint();
        }
        if events.changed {
            ctx.request_repaint();
        }
    }

    fn position(&self, id: WebViewId) -> Option<usize> {
        self.tabs.iter().position(|t| t.view.as_ref().is_some_and(|v| v.id() == id))
    }
}

fn mouse_button(b: PointerButton) -> MouseButton {
    match b {
        PointerButton::Secondary => MouseButton::Secondary,
        PointerButton::Middle => MouseButton::Auxiliary,
        _ => MouseButton::Primary,
    }
}

impl eframe::App for Browser {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shortcuts(ctx);
        let title = self.tabs.get(self.active).map_or_else(|| "Plasma Fox".into(), |t| format!("{} — Plasma Fox", t.title()));
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
        let chrome = ctx.style().visuals.widgets.noninteractive.bg_fill;
        let bar = egui::Frame::NONE.fill(chrome).inner_margin(egui::Margin::symmetric(8.0, 6.0));
        let mut open = true;
        egui::TopBottomPanel::top("tabs").frame(bar).show_separator_line(false).show(ctx, |ui| open = self.tab_strip(ui));
        if !open {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        egui::TopBottomPanel::top("toolbar").frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::symmetric(8.0, 6.0))).show(ctx, |ui| self.toolbar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| match &self.engine {
            Err(error) => {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.3);
                    ui.heading("Silnik Servo nie wystartował");
                    ui.label(RichText::new(error.as_str()).color(ui.visuals().weak_text_color()));
                });
            }
            Ok(_) if self.view().is_none() => self.new_tab_page(ui),
            Ok(_) => self.page(ui),
        });
    }

    fn tick(&mut self, ctx: &egui::Context) {
        self.pump(ctx);
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(8))
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let text: Vec<String> = self.history.iter().map(|v| format!("{}\t{}", v.url, v.title)).collect();
        storage.set_string(HISTORY_KEY, text.join("\n"));
    }
}

const GL_DEFAULTS: [(&str, &str); 4] = [("XDG_RUNTIME_DIR", "/tmp"), ("EGL_PLATFORM", "surfaceless"), ("LIBGL_ALWAYS_SOFTWARE", "1"), ("GALLIUM_DRIVER", "llvmpipe")];

fn main() -> eframe::Result {
    for (name, value) in GL_DEFAULTS {
        if std::env::var_os(name).is_none() {
            unsafe { std::env::set_var(name, value) };
        }
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let viewport = eframe::ViewportBuilder::default().with_title("Plasma Fox").with_inner_size([1180.0, 780.0]).with_min_inner_size([480.0, 320.0]);
    eframe::run_native("plasma-fox", eframe::NativeOptions { viewport, ..Default::default() }, Box::new(|cc| Ok(Box::new(Browser::new(cc)))))
}
