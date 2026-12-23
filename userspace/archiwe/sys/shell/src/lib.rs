//! A desktop shell on top of loom: the application catalogue from
//! `/usr/share/apps/*.app`, the launcher, global shortcuts and window rules.

#![no_std]

extern crate alloc;

pub mod apps;
pub mod keys;

use alloc::string::String;
use alloc::vec::Vec;

use sys_theme::Theme;
use sys_theme::windows::{self, WindowRules};
use vise::{Canvas, Image, Rect};
use wire::{Conn, Decoration, Event, State, Surface, WindowInfo};

pub use apps::{Catalog, LaunchError, Launcher};

pub struct Desktop {
    pub conn: Conn,
    pub screen: Rect,
    pub theme: Theme,
    pub state: State,
    pub windows: Vec<(WindowInfo, String)>,
    /// Icons windows set for themselves (RQ_ICON): window id, image path.
    pub icons: Vec<(u64, String)>,
    background: Surface,
    overlay: Surface,
    backdrop: Image,
    damage: Vec<Rect>,
    cursor: u64,
    grabbed: bool,
    rules: WindowRules,
    styled: Vec<(u64, String)>,
    rules_stamp: Option<(String, u64)>,
    rules_checked: u64,
}

const RULES_CHECK_MS: u64 = 2000;

fn program_of(pid: u64) -> String {
    rt::dev::processes().into_iter().find(|p| p.pid as u64 == pid).map(|p| String::from(p.name())).unwrap_or_default()
}

impl Desktop {
    pub fn start(theme: Theme) -> Option<Desktop> {
        let conn = Conn::connect(true)?;
        let (w, h) = (conn.width as i32, conn.height as i32);
        let background = conn.create(wire::ROLE_BACKGROUND, w, h, (w, h))?;
        let overlay = conn.create(wire::ROLE_OVERLAY, w, h, (w, h))?;
        conn.decor(&theme.decor());
        let mut desktop = Desktop {
            conn,
            screen: Rect::new(0, 0, w, h),
            theme,
            state: State::default(),
            windows: Vec::new(),
            icons: Vec::new(),
            background,
            overlay,
            backdrop: Image::new(w, h, 0xFF10_0C1C),
            damage: Vec::new(),
            cursor: wire::CURSOR_ARROW,
            grabbed: false,
            rules: WindowRules::load(),
            styled: Vec::new(),
            rules_stamp: rt::config::active(windows::CONFIG_NAME),
            rules_checked: 0,
        };
        desktop.conn.set_opacity(wire::WINDOW_DEFAULTS, desktop.rules.default_opacity());
        desktop.overlay.buffer().fill(0);
        desktop.conn.commit(&desktop.overlay, 0, 0, w, h);
        desktop.refresh_windows();
        Some(desktop)
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.conn.decor(&theme.decor());
        self.theme = theme;
    }

    pub fn set_wallpaper(&mut self, img: &Image) {
        let (w, h) = (self.screen.w, self.screen.h);
        if img.width != w || img.height != h {
            return;
        }
        let buf = self.background.buffer();
        for (dst, src) in buf.iter_mut().zip(img.pixels.iter()) {
            *dst = src | 0xFF00_0000;
        }
        self.conn.commit(&self.background, 0, 0, w, h);
        self.backdrop = vise::blur::frosted(img, self.theme.metrics.blur as i32);
    }

    pub fn backdrop(&self) -> &Image {
        &self.backdrop
    }

    pub fn overlay(&mut self) -> Canvas<'_> {
        let (w, h) = (self.screen.w, self.screen.h);
        Canvas::new(&mut self.overlay.buffer()[..(w * h) as usize], w, h).layer().with_backdrop(&self.backdrop)
    }

    pub fn clear(&mut self, rect: Rect) {
        self.overlay().clear(rect);
        self.damage(rect);
    }

    pub fn damage(&mut self, rect: Rect) {
        let rect = rect.intersect(&self.screen);
        if rect.is_empty() {
            return;
        }
        let mut merged = rect;
        self.damage.retain(|d| {
            let overlaps = d.intersects(&merged.outset(16));
            if overlaps {
                merged = merged.union(d);
            }
            !overlaps
        });
        self.damage.push(merged);
    }

    pub fn present(&mut self) {
        for r in core::mem::take(&mut self.damage) {
            self.conn.commit(&self.overlay, r.x, r.y, r.w, r.h);
        }
    }

    pub fn reserve(&self, area: Rect, gap: i32) {
        self.conn.area(area.x, area.y, area.w, area.h, gap);
    }

    pub fn work_area(&self, top: i32, bottom: i32, left: i32, right: i32) -> Rect {
        let s = self.screen;
        Rect::new(s.x + left, s.y + top, s.w - left - right, s.h - top - bottom)
    }

    pub fn bind(&self, index: u64, mods: u8, usage: u16) {
        self.conn.bind(index, mods, usage);
    }

    pub fn set_cursor(&mut self, shape: u64) {
        if shape != self.cursor {
            self.cursor = shape;
            self.conn.cursor(&self.overlay, shape);
        }
    }

    pub fn grab_keyboard(&mut self, on: bool) {
        if on != self.grabbed {
            self.grabbed = on;
            self.conn.grab(&self.overlay, on as u64);
        }
    }

    pub fn refresh_windows(&mut self) {
        self.windows = self.conn.windows();
        self.icons = self.windows.iter().filter_map(|(w, _)| self.conn.icon_of(w.id).map(|p| (w.id, p))).collect();
        self.styled.retain(|(id, _)| self.windows.iter().any(|(w, _)| w.id == *id));
        let fresh: Vec<(WindowInfo, String)> = self.windows.iter().filter(|(w, title)| !self.styled.iter().any(|(id, t)| *id == w.id && t == title)).cloned().collect();
        for (info, title) in fresh {
            self.apply_rule(&info, &title);
            self.styled.retain(|(id, _)| *id != info.id);
            self.styled.push((info.id, title));
        }
    }

    fn apply_rule(&self, info: &WindowInfo, title: &str) {
        let program = program_of(info.owner);
        let rule = self.rules.find(title, &program);
        let decoration = rule.map(|r| r.decoration).or(Some(self.rules.defaults.decoration).filter(|d| *d != Decoration::System));
        self.conn.set_decoration(info.id, decoration);
        match rule.and_then(|r| r.opacity) {
            Some(o) => self.conn.set_opacity(info.id, o),
            None => self.conn.clear_opacity(info.id),
        }
    }

    /// Picks up edits of windows.conf (from Settings or by hand) without logging out.
    pub fn poll_rules(&mut self, now: u64) {
        if now < self.rules_checked + RULES_CHECK_MS {
            return;
        }
        self.rules_checked = now;
        let stamp = rt::config::active(windows::CONFIG_NAME);
        if stamp == self.rules_stamp {
            return;
        }
        self.rules_stamp = stamp;
        self.rules = WindowRules::load();
        self.conn.set_opacity(wire::WINDOW_DEFAULTS, self.rules.default_opacity());
        self.styled.clear();
        self.refresh_windows();
    }

    pub fn focused_title(&self) -> String {
        self.windows.iter().find(|(w, _)| w.focused).map(|(_, t)| t.clone()).unwrap_or_default()
    }

    pub fn wait(&mut self, timeout_ms: u64) -> Vec<Event> {
        let events = self.conn.wait(timeout_ms.min(RULES_CHECK_MS));
        self.poll_rules(rt::time::now_ms());
        for e in &events {
            match e {
                Event::State(s) => self.state = *s,
                Event::Windows => self.refresh_windows(),
                _ => {}
            }
        }
        events
    }

    pub fn activate(&self, window: u64) {
        let minimized = self.windows.iter().any(|(w, _)| w.id == window && w.minimized);
        self.conn.wm(if minimized { wire::WM_RESTORE } else { wire::WM_FOCUS }, window, 0);
    }

    pub fn minimize(&self, window: u64) {
        self.conn.wm(wire::WM_MINIMIZE, window, 0);
    }

    pub fn close(&self, window: u64) {
        self.conn.wm(wire::WM_CLOSE, window, 0);
    }

    pub fn maximize(&self, window: u64) {
        self.conn.wm(wire::WM_MAXIMIZE, window, 0);
    }

    pub fn workspace(&self, n: usize) {
        self.conn.wm(wire::WM_WORKSPACE, 0, n as u64);
    }

    pub fn send_to_workspace(&self, window: u64, n: usize) {
        self.conn.wm(wire::WM_SEND, window, n as u64);
    }

    pub fn tiling(&self, mode: u64) {
        self.conn.wm(wire::WM_TILING, 0, mode);
    }

    pub fn owners(&self) -> Vec<u64> {
        self.windows.iter().map(|(w, _)| w.owner).collect()
    }
}
