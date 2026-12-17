use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::time::now_ms;
use sys_dock::{Action as DockAction, Config as DockConfig, Dock, Edge};
use sys_panel::Toasts;
use sys_shell::{Catalog, Desktop, Launcher};
use sys_theme::Theme;
use sys_wallpaper::{Source, Wallpaper};
use sys_widgets::icons::{Icon, icon_by_name};
use sys_widgets::{AppGrid, GridResult, Input, Menu, MenuItem, MenuResult, Ui, UiState};
use vise::text::{Align, Weight};
use vise::{Color, Image, Rect};
use wire::Event;

use crate::frame::{self, Ctx, Effect, Frame, Motion, Painter};
use crate::host::{Command, Host, WindowEntry};
use crate::node::{Layer, LayerKind, Script, Spec};
use crate::style::{Inherited, Style};
use crate::value::Value;

const BIND_BASE: u64 = 1000;
const IDLE_MS: u64 = 1000;
const WALLPAPER_CHECK_MS: u64 = 2000;
const KEY_ESCAPE: u16 = 0x29;
pub const LAUNCHER: &str = "launcher";

struct DockMenu {
    menu: Menu,
    item: usize,
}

pub struct Runtime<S: Script> {
    spec: Spec,
    styles: &'static [Style],
    script: S,
    host: Host,
    desk: Desktop,
    wallpaper_config: Option<(String, u64)>,
    wallpaper_checked: u64,
    catalog: Catalog,
    launcher: Launcher,
    dock: Option<Dock>,
    dock_menu: Option<DockMenu>,
    toasts: Toasts,
    toasts_top: i32,
    grid: AppGrid,
    input: Input,
    ui: UiState,
    motion: Motion,
    hovered: Vec<u64>,
    images: BTreeMap<(&'static str, i32, i32), Option<Image>>,
    drawn: Vec<Rect>,
    reserved: Rect,
    accent: Option<Color>,
    timers: Vec<u64>,
    suppress: Option<String>,
    grabbed: bool,
    animating: bool,
    launcher_layer: bool,
    dirty: bool,
}

fn wallpaper_from(spec: &str, fit: &str) -> Wallpaper {
    if spec.contains('=') {
        return Wallpaper::parse(spec);
    }
    let mut wp = Wallpaper::parse(&format!("fit = {fit}"));
    if let Some(source) = Source::parse(spec) {
        wp.source = source;
    }
    wp
}

impl<S: Script> Runtime<S> {
    pub fn new(mut spec: Spec, script: S, desk: Desktop) -> Runtime<S> {
        let mut uid = 1;
        for layer in spec.layers.iter_mut() {
            layer.node.number(&mut uid);
        }
        let catalog = Catalog::load(sys_shell::apps::APPS_DIR);
        let screen = desk.screen;
        let mut dock = None;
        for layer in &spec.layers {
            if let LayerKind::Dock(d) = layer.kind {
                let plate = spec.styles[0][layer.node.styles[0] as usize].look;
                let config = DockConfig {
                    edge: Edge::parse(d.edge).unwrap_or(Edge::Bottom),
                    tile: d.tile,
                    magnify: d.magnify,
                    margin: d.margin,
                    autohide: d.autohide,
                    launcher: d.launcher,
                    plate: plate.is_visible().then_some(plate),
                    indicator: d.indicator,
                };
                let mut new_dock = Dock::new(screen, config);
                let pinned = if d.pinned.is_empty() { catalog.pinned() } else { d.pinned.iter().filter_map(|id| catalog.find(id).cloned()).collect() };
                new_dock.set_pinned(pinned);
                dock = Some(new_dock);
            }
        }
        let toasts_top = spec
            .layers
            .iter()
            .find(|l| matches!(l.kind, LayerKind::Toasts))
            .and_then(|l| spec.styles[0][l.node.styles[0] as usize].top)
            .and_then(|t| t.resolve(screen.h))
            .unwrap_or(40);
        let host = Host {
            utc_offset_min: spec.utc_offset_min,
            workspaces: spec.workspaces,
            screen: (screen.w, screen.h),
            dark: spec.dark,
            now: now_ms(),
            apps: catalog.apps.iter().map(|a| (a.id.clone(), a.name.clone(), String::from(a.icon.name()))).collect(),
            ..Host::default()
        };
        let now = now_ms();
        let timers = spec.events.timers.iter().map(|(every, _)| now + every).collect();
        let styles = spec.styles[0];
        let mut rt = Runtime {
            spec,
            styles,
            script,
            host,
            desk,
            wallpaper_config: None,
            wallpaper_checked: 0,
            catalog,
            launcher: Launcher::default(),
            dock,
            dock_menu: None,
            toasts: Toasts::default(),
            toasts_top,
            grid: AppGrid::default(),
            input: Input::default(),
            ui: UiState::default(),
            motion: Motion::default(),
            hovered: Vec::new(),
            images: BTreeMap::new(),
            drawn: Vec::new(),
            reserved: Rect::default(),
            accent: None,
            timers,
            suppress: None,
            grabbed: false,
            animating: false,
            launcher_layer: false,
            dirty: true,
        };
        rt.launcher_layer = rt.spec.layers.iter().any(|l| matches!(l.kind, LayerKind::Launcher));
        rt.apply_theme();
        rt.wallpaper_config = sys_wallpaper::active_config();
        let wallpaper = sys_wallpaper::load_config().unwrap_or_else(|| wallpaper_from(rt.spec.wallpaper, rt.spec.fit));
        rt.apply_wallpaper(&wallpaper);
        rt.bind_keys();
        rt.sync_windows();
        rt.script.init(&mut rt.host);
        if let Some(h) = rt.spec.events.start {
            rt.script.run(h, &mut rt.host, &[]);
        }
        rt.process_commands();
        rt
    }

    fn theme(&self) -> Theme {
        let vars = if self.host.dark { &self.spec.theme[0] } else { &self.spec.theme[1] };
        vars.theme(self.host.dark, self.accent)
    }

    fn apply_theme(&mut self) {
        self.styles = if self.host.dark || self.spec.styles[1].is_empty() { self.spec.styles[0] } else { self.spec.styles[1] };
        let theme = self.theme();
        self.desk.set_theme(theme);
        if let Some(look) = &self.spec.window[if self.host.dark { 0 } else { 1 }] {
            self.desk.conn.look(look);
        }
        self.dirty = true;
    }

    fn apply_wallpaper(&mut self, wp: &Wallpaper) {
        let s = self.desk.screen;
        let img = wp.render_or_default(s.w, s.h);
        self.desk.set_wallpaper(&img);
        self.dirty = true;
    }

    fn bind_keys(&self) {
        for (i, (mods, usage, _)) in self.spec.events.binds.iter().enumerate() {
            self.desk.bind(BIND_BASE + i as u64, *mods, *usage);
        }
    }

    fn sync_windows(&mut self) {
        let owners = self.desk.owners();
        self.launcher.identify(&owners, &self.catalog);
        if let Some(dock) = self.dock.as_mut() {
            let (launcher, catalog) = (&self.launcher, &self.catalog);
            dock.sync(&self.desk.windows, &self.desk.icons, |pid| launcher.app_of(pid).and_then(|id| catalog.find(&id).cloned()));
        }
        self.host.windows = self
            .desk
            .windows
            .iter()
            .map(|(w, title)| WindowEntry { id: w.id, title: title.clone(), focused: w.focused, minimized: w.minimized, workspace: w.workspace as usize })
            .collect();
        self.dirty = true;
    }

    fn snapshot(&mut self, now: u64) {
        let h = &mut self.host;
        h.now = now;
        h.workspace = self.desk.state.workspace;
        h.title = self.desk.focused_title();
    }

    fn run_handler(&mut self, handler: u16, scope: &[Value]) {
        self.snapshot(now_ms());
        self.script.run(handler, &mut self.host, scope);
        self.dirty = true;
    }

    fn notify(&mut self, title: &str, body: &str, icon: Icon) {
        self.toasts.push(title, body, icon, now_ms(), 3500);
        self.dirty = true;
    }

    fn launch(&mut self, target: &str, args: &[String]) {
        let app = self.catalog.find(target).cloned();
        let result = match app {
            Some(app) if args.is_empty() => self.launcher.launch(&app).map(|_| app.name.clone()),
            _ => {
                // an app with arguments runs its program with them, e.g. launch("ustawienia", "siec")
                let path = match &app {
                    Some(app) => app.exec.clone(),
                    None if target.starts_with('/') => String::from(target),
                    None => format!("/usr/bin/{target}"),
                };
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                self.launcher.run(&path, &refs).map(|_| path)
            }
        };
        if let Err(e) = result {
            self.notify(target, &rt::i18n::trf("Nie udało się uruchomić: {}", &[&format!("{e:?}")]), Icon::Info);
        }
    }

    fn focused_window(&self) -> Option<u64> {
        self.desk.windows.iter().find(|(w, _)| w.focused).map(|(w, _)| w.id)
    }

    fn process_commands(&mut self) {
        while !self.host.commands.is_empty() {
            let commands = core::mem::take(&mut self.host.commands);
            for c in commands {
                self.command(c);
            }
        }
    }

    fn command(&mut self, c: Command) {
        self.dirty = true;
        match c {
            Command::Notify { title, body, icon } => self.notify(&title, &body, icon_by_name(&icon).unwrap_or(Icon::Info)),
            Command::Launch { target, args } => self.launch(&target, &args),
            Command::Toggle(name) | Command::Show(name) if self.suppress.as_deref() == Some(name.as_str()) => {
                self.host.open.retain(|n| *n != name);
            }
            Command::Show(name) | Command::Toggle(name) => {
                if name == LAUNCHER && self.host.is_open(LAUNCHER) {
                    self.grid.reset();
                    self.ui.set_focus(None);
                }
            }
            Command::Hide(_) => {}
            Command::Workspace(n) => self.desk.workspace(n),
            Command::Activate(id) => self.desk.activate(id),
            Command::CloseWindow => {
                if let Some(w) = self.focused_window() {
                    self.desk.close(w);
                }
            }
            Command::MinimizeWindow => {
                if let Some(w) = self.focused_window() {
                    self.desk.minimize(w);
                }
            }
            Command::MaximizeWindow => {
                if let Some(w) = self.focused_window() {
                    self.desk.maximize(w);
                }
            }
            Command::Wallpaper(spec) => {
                let wp = wallpaper_from(&spec, self.spec.fit);
                self.apply_wallpaper(&wp);
            }
            Command::Dark(dark) => {
                self.host.dark = dark;
                self.apply_theme();
            }
            Command::Accent(color) => {
                self.accent = Some(color);
                self.apply_theme();
            }
            Command::Power(action) => {
                let action = if action == "reboot" { "reboot" } else { "poweroff" };
                if rt::fs::write("sys:/power", action.as_bytes()).is_err() {
                    self.notify(rt::i18n::tr("Zasilanie"), rt::i18n::tr("Brak dostępu do sys:/power"), Icon::Power);
                }
            }
        }
    }

    pub fn handle_event(&mut self, event: &Event) {
        match *event {
            Event::Windows => {
                self.sync_windows();
                if let Some(h) = self.spec.events.windows {
                    self.run_handler(h, &[]);
                }
            }
            Event::State(_) => self.dirty = true,
            Event::Super => match self.spec.events.super_key {
                Some(h) => self.run_handler(h, &[]),
                None => {
                    if self.has_launcher() {
                        crate::host::toggle(&mut self.host, &[Value::from(LAUNCHER)]);
                    }
                }
            },
            Event::Bind(b) if b >= BIND_BASE => {
                if let Some(&(_, _, h)) = self.spec.events.binds.get((b - BIND_BASE) as usize) {
                    self.run_handler(h, &[]);
                }
            }
            _ => {
                if self.input.feed(event) {
                    self.dirty = true;
                }
            }
        }
        self.process_commands();
    }

    fn has_launcher(&self) -> bool {
        self.launcher_layer
    }

    /// The wallpaper the user picked in Settings replaces the project's
    /// default and is followed live.
    fn poll_wallpaper(&mut self, now: u64) {
        if now < self.wallpaper_checked + WALLPAPER_CHECK_MS {
            return;
        }
        self.wallpaper_checked = now;
        let config = sys_wallpaper::active_config();
        if config != self.wallpaper_config {
            self.wallpaper_config = config;
            if let Some(wp) = sys_wallpaper::load_config() {
                self.apply_wallpaper(&wp);
            }
        }
    }

    fn tick_timers(&mut self, now: u64) {
        for i in 0..self.timers.len() {
            if now >= self.timers[i] {
                let (every, h) = self.spec.events.timers[i];
                self.timers[i] = now + every;
                self.run_handler(h, &[]);
            }
        }
        self.process_commands();
    }

    fn reserve(&mut self, layers: &[Layer], frames: &[(usize, Frame)]) {
        let s = self.desk.screen;
        let (mut top, mut bottom, mut left, mut right) = (0, 0, 0, 0);
        for (i, f) in frames {
            if !layers[*i].reserve {
                continue;
            }
            let r = f.rect;
            let wide = r.w >= s.w / 2;
            let tall = r.h >= s.h / 2;
            if wide && r.bottom() <= s.y + s.h / 4 {
                top = top.max(r.bottom() - s.y);
            } else if wide && r.y >= s.bottom() - s.h / 4 {
                bottom = bottom.max(s.bottom() - r.y);
            } else if tall && r.right() <= s.x + s.w / 4 {
                left = left.max(r.right() - s.x);
            } else if tall && r.x >= s.right() - s.w / 4 {
                right = right.max(s.right() - r.x);
            }
        }
        if let Some(dock) = &self.dock {
            let d = dock.reserved();
            match dock.config.edge {
                Edge::Bottom => bottom = bottom.max(d.h),
                Edge::Left => left = left.max(d.w),
                Edge::Right => right = right.max(d.w),
            }
        }
        let area = self.desk.work_area(top, bottom, left, right);
        if area != self.reserved {
            self.reserved = area;
            self.desk.reserve(area.inset(8), 10);
        }
    }

    fn dock_action(&mut self, action: DockAction) {
        match action {
            DockAction::Launch(app) => self.launch(&app.id, &[]),
            DockAction::Focus(w) => self.desk.activate(w),
            DockAction::Minimize(w) => self.desk.minimize(w),
            DockAction::Close(w) => self.desk.close(w),
            DockAction::Launcher => {
                crate::host::toggle(&mut self.host, &[Value::from(LAUNCHER)]);
                self.process_commands();
            }
            DockAction::Menu { item, anchor } => {
                let Some(entry) = self.dock.as_ref().and_then(|d| d.items().get(item)) else { return };
                let mut items = vec![MenuItem::new(entry.label()).disabled(), MenuItem::separator()];
                if entry.app.is_some() {
                    items.push(MenuItem::new("Nowe okno"));
                }
                items.push(MenuItem::new("Minimalizuj"));
                items.push(if entry.windows.is_empty() { MenuItem::new("Zamknij").disabled() } else { MenuItem::new("Zamknij") });
                let font = self.desk.theme.metrics.font;
                let menu = Menu::new(items, Rect::new(anchor.x, anchor.y - 4, anchor.w, 0), self.desk.screen, font);
                self.dock_menu = Some(DockMenu { menu, item });
            }
        }
        self.dirty = true;
    }

    fn dock_menu_choice(&mut self, item: usize, label: &str) {
        let Some(entry) = self.dock.as_ref().and_then(|d| d.items().get(item)).cloned() else { return };
        match label {
            "Nowe okno" => {
                if let Some(app) = entry.app {
                    self.launch(&app.id, &[]);
                }
            }
            "Minimalizuj" => entry.windows.iter().for_each(|&w| self.desk.minimize(w)),
            "Zamknij" => entry.windows.iter().for_each(|&w| self.desk.close(w)),
            _ => {}
        }
    }

    fn visible(&self, kind: &LayerKind) -> bool {
        match kind {
            LayerKind::Static | LayerKind::Dock(_) | LayerKind::Toasts => true,
            LayerKind::Popup { name, .. } => self.host.is_open(name),
            LayerKind::Launcher => self.host.is_open(LAUNCHER),
        }
    }

    fn autoclose(&mut self, layers: &[Layer], frames: &[(usize, Frame)], input: &Input) {
        if !input.pressed {
            return;
        }
        self.suppress = None;
        let (x, y) = (input.x, input.y);
        let mut closing = Vec::new();
        for (i, f) in frames {
            if let LayerKind::Popup { name, autoclose: true } = layers[*i].kind
                && !f.rect.contains(x, y)
            {
                closing.push(String::from(name));
            }
        }
        for name in closing {
            self.host.open.retain(|n| *n != name);
            self.suppress = Some(name);
            self.dirty = true;
        }
    }

    pub fn frame(&mut self, now: u64) {
        if self.toasts.expire(now) {
            self.dirty = true;
        }
        let input = core::mem::take(&mut self.input);
        let animating = self.dock.as_ref().is_some_and(|d| d.animating(now)) || self.motion.animating(self.styles, now);
        self.animating = animating;
        if !(self.dirty || animating || input.active() || input.inside) {
            self.input = input;
            self.input.end_frame();
            return;
        }
        self.dirty = false;
        self.snapshot(now);
        if input.keys.iter().any(|k| k.usage == KEY_ESCAPE) {
            if self.dock_menu.take().is_none()
                && let Some(top) = self.host.open.pop()
            {
                self.suppress = Some(top);
            }
            self.dirty = true;
        }
        let theme = self.desk.theme.clone();
        let screen = self.desk.screen;
        let base = Inherited { color: theme.palette.text, font_size: theme.metrics.font, weight: Weight::Regular, align: Align::Left };
        let layers = core::mem::take(&mut self.spec.layers);
        let mut frames: Vec<(usize, Frame)> = Vec::new();
        {
            let pressed = self.ui.active();
            let mut ctx = Ctx { script: &mut self.script, host: &mut self.host, styles: self.styles, hovered: &self.hovered, pressed, motion: &mut self.motion };
            for (i, layer) in layers.iter().enumerate() {
                let shown = match layer.kind {
                    LayerKind::Static | LayerKind::Dock(_) | LayerKind::Toasts => true,
                    LayerKind::Popup { name, .. } => ctx.host.is_open(name),
                    LayerKind::Launcher => false,
                };
                if !shown || matches!(layer.kind, LayerKind::Dock(_) | LayerKind::Toasts) {
                    continue;
                }
                let mut out = Vec::new();
                frame::build(&layer.node, &mut ctx, &mut Vec::new(), (0, false, false), base, &mut out);
                for mut f in out {
                    frame::place_root(&mut f, screen);
                    frames.push((i, f));
                }
            }
        }
        self.autoclose(&layers, &frames, &input);
        frames.retain(|(i, _)| self.visible(&layers[*i].kind));
        self.reserve(&layers, &frames);
        let mut hovered = Vec::new();
        if input.inside {
            if let Some((_, f)) = frames.iter().rev().find(|(_, f)| f.rect.contains(input.x, input.y)) {
                frame::hit_path(f, input.x, input.y, &mut hovered);
            }
        }
        if hovered != self.hovered {
            self.hovered = hovered;
            self.dirty = true;
        }
        let mut effects = Vec::new();
        let mut dock_action = None;
        let mut menu_choice = None;
        let mut grid_result = GridResult::None;
        let popup_open = frames.iter().any(|(i, _)| matches!(layers[*i].kind, LayerKind::Popup { .. }));
        if self.dock_menu.is_none() && !self.host.is_open(LAUNCHER) && !popup_open {
            if let Some(dock) = self.dock.as_mut() {
                dock_action = dock.handle(&input, now);
            }
        }
        if let Some(m) = self.dock_menu.as_mut() {
            match m.menu.handle(&input) {
                MenuResult::Chosen(i) => menu_choice = Some((m.item, m.menu.items[i].label.clone())),
                MenuResult::Dismissed => menu_choice = Some((usize::MAX, String::new())),
                MenuResult::None => {}
            }
        }
        for r in core::mem::take(&mut self.drawn) {
            self.desk.clear(r);
        }
        let mut drawn = Vec::new();
        let launcher_open = self.host.is_open(LAUNCHER) && self.has_launcher();
        let script = &self.script;
        let get = |v: u16| script.get(v);
        let mut painter = Painter { styles: self.styles, motion: &self.motion, now, images: &mut self.images, effects: Vec::new(), get: &get };
        let mut canvas = self.desk.overlay();
        {
            let mut ui = Ui::new(&mut canvas, &theme, &input, &mut self.ui);
            for (i, layer) in layers.iter().enumerate() {
                match layer.kind {
                    LayerKind::Dock(_) => {
                        if let Some(dock) = self.dock.as_mut() {
                            dock.draw(ui.canvas, &theme, now);
                            drawn.push(dock.bounds(now).outset(24));
                        }
                    }
                    LayerKind::Toasts => {
                        if !self.toasts.list.is_empty() {
                            self.toasts.draw(ui.canvas, &theme, screen, self.toasts_top - 12);
                            drawn.push(self.toasts.area(screen, self.toasts_top - 12).outset(30));
                        }
                    }
                    LayerKind::Launcher => {
                        if launcher_open {
                            grid_result = self.grid.show(&mut ui, screen, &self.catalog.apps);
                            drawn.push(screen);
                        }
                    }
                    _ => {
                        for (_, f) in frames.iter().filter(|(fi, _)| *fi == i) {
                            painter.draw(f, &mut ui);
                            drawn.push(frame::bounds(f).outset(2));
                        }
                    }
                }
            }
            if let Some(m) = &self.dock_menu {
                m.menu.draw(&mut ui);
                drawn.push(m.menu.rect.outset(30));
            }
            ui.finish();
        }
        drop(canvas);
        effects.append(&mut painter.effects);
        let cursor = self.ui.cursor();
        for r in &drawn {
            self.desk.damage(*r);
        }
        self.drawn = drawn;
        self.desk.set_cursor(cursor);
        self.desk.present();
        self.spec.layers = layers;
        let keyboard = launcher_open || self.ui.focused().is_some();
        if keyboard != self.grabbed {
            self.grabbed = keyboard;
            self.desk.grab_keyboard(keyboard);
        }
        for e in effects {
            match e {
                Effect::Set(var, value) => {
                    self.script.set(var, value);
                    self.dirty = true;
                }
                Effect::Run(h, scope) => self.run_handler(h, &scope),
            }
        }
        match grid_result {
            GridResult::Launch(i) => {
                self.host.open.retain(|n| n != LAUNCHER);
                if let Some(app) = self.catalog.apps.get(i).cloned() {
                    self.launch(&app.id, &[]);
                    self.notify(&app.name, rt::i18n::tr("Uruchamianie…"), app.icon);
                }
            }
            GridResult::Close => {
                self.host.open.retain(|n| n != LAUNCHER);
                self.dirty = true;
            }
            GridResult::None => {}
        }
        if let Some((item, label)) = menu_choice {
            self.dock_menu = None;
            self.dirty = true;
            if item != usize::MAX {
                self.dock_menu_choice(item, &label);
            }
        }
        if let Some(a) = dock_action {
            self.dock_action(a);
        }
        self.process_commands();
        self.input = input;
        self.input.end_frame();
    }

    fn next_wake(&self, now: u64) -> u64 {
        let mut wake = now + IDLE_MS;
        if self.dirty {
            return now;
        }
        for &t in &self.timers {
            wake = wake.min(t);
        }
        if let Some(t) = self.dock.as_ref().and_then(|d| d.next_wake(now)) {
            wake = wake.min(t);
        }
        if let Some(t) = self.toasts.next_wake(now) {
            wake = wake.min(t);
        }
        if self.animating {
            wake = wake.min(now + 16);
        }
        wake
    }

    pub fn run(mut self) -> ! {
        loop {
            let now = now_ms();
            let wait = self.next_wake(now).saturating_sub(now).max(1);
            for event in self.desk.wait(wait) {
                self.handle_event(&event);
            }
            for (_, code) in self.launcher.reap() {
                if code != 0 {
                    self.notify(rt::i18n::tr("Program zakończony"), &rt::i18n::trf("kod wyjścia {}", &[&format!("{code}")]), Icon::Info);
                }
            }
            let now = now_ms();
            self.poll_wallpaper(now);
            self.tick_timers(now);
            self.frame(now);
        }
    }
}

pub fn start<S: Script>(spec: Spec, script: S) {
    crate::install_fonts();
    let theme = spec.theme[if spec.dark { 0 } else { 1 }].theme(spec.dark, None);
    let Some(desk) = Desktop::start(theme) else {
        rt::println!("{}: kompozytor odmówił (czy działa już inna powłoka?)", spec.name);
        return;
    };
    Runtime::new(spec, script, desk).run();
}
