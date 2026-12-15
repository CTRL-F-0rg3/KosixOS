#![no_std]
#![no_main]

//! Muzyka: the music player. Plays WAV and MP3 files from `~/Muzyka`
//! or the files given on the command line.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::i18n::{tr, trf};
use sound::{Output, Track};
use sys_app::sys_widgets::icons::{Icon, draw_icon};
use sys_app::sys_widgets::{Column, Row, Ui, child, id};
use sys_app::vise::{Align, Color, Paint, Rect, Weight};
use sys_app::{App, Control, Frame};

rt::entry!(main);

const LIBRARY_DIR: &str = "Muzyka";
const SCAN_DEPTH: usize = 3;
const ROW: i32 = 44;
const SIDE_W: i32 = 300;
const PLAYING_TICK_MS: u64 = 20;
/// Going back within this time restarts the song instead.
const RESTART_MS: u64 = 3000;
/// Cover gradients, picked by the position of the song in the library.
const COVERS: [(u32, u32); 6] =
    [(0x8B5CF6, 0x3B82F6), (0xF43F5E, 0xF59E0B), (0x10B981, 0x06B6D4), (0xD946EF, 0x6366F1), (0xF59E0B, 0xEF4444), (0x06B6D4, 0x8B5CF6)];
const USAGE_SPACE: u16 = 0x2C;
const USAGE_RIGHT: u16 = 0x4F;
const USAGE_LEFT: u16 = 0x50;

struct Song {
    path: String,
    title: String,
    format: String,
}

impl Song {
    fn new(path: String) -> Song {
        let file = path.rsplit('/').next().unwrap_or(&path);
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        Song { title: stem.replace('_', " "), format: ext.to_uppercase(), path }
    }
}

fn scan(dir: &str, depth: usize, out: &mut Vec<Song>) {
    let Ok(mut entries) = rt::fs::read_dir(dir) else { return };
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    for e in entries {
        let path = format!("{dir}/{}", e.name);
        if e.is_dir && depth > 0 {
            scan(&path, depth - 1, out);
        } else if !e.is_dir && sound::is_audio(&e.name) {
            out.push(Song::new(path));
        }
    }
}

fn library() -> Vec<Song> {
    let mut songs = Vec::new();
    if let Some(home) = rt::env::var("HOME") {
        scan(&format!("{home}/{LIBRARY_DIR}"), SCAN_DEPTH, &mut songs);
    }
    songs
}

fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

struct Player {
    songs: Vec<Song>,
    current: Option<usize>,
    track: Option<Track>,
    output: Option<Output>,
    error: Option<String>,
    scroll: i32,
    /// Where the position slider is being dragged to, in milliseconds.
    seeking: Option<i32>,
    volume: i32,
    muted: bool,
    shown_second: u64,
}

impl Player {
    fn new(songs: Vec<Song>) -> Player {
        Player {
            songs,
            current: None,
            track: None,
            output: None,
            error: None,
            scroll: 0,
            seeking: None,
            volume: sound::volume().unwrap_or(70) as i32,
            muted: sound::mute(),
            shown_second: u64::MAX,
        }
    }

    fn playing(&self) -> bool {
        self.track.is_some() && self.output.as_ref().is_some_and(|o| !o.paused())
    }

    fn position_ms(&self) -> u64 {
        self.track.as_ref().map_or(0, Track::position_ms)
    }

    fn duration_ms(&self) -> u64 {
        self.track.as_ref().and_then(Track::duration_ms).unwrap_or(0)
    }

    fn play(&mut self, index: usize) {
        self.current = Some(index);
        self.track = None;
        let track = match Track::open(&self.songs[index].path) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(format!("{}: {}", self.songs[index].title, tr(e.message())));
                return;
            }
        };
        if self.output.is_none() {
            match Output::open() {
                Ok(o) => self.output = Some(o),
                Err(e) => {
                    self.error = Some(trf("{} — czy działa sterownik soundd?", &[tr(e.message())]));
                    return;
                }
            }
        }
        let output = self.output.as_mut().unwrap();
        output.resume();
        output.restart();
        self.track = Some(track);
        self.error = None;
    }

    fn toggle(&mut self) {
        match (&mut self.output, &self.track) {
            (Some(o), Some(_)) if o.paused() => o.resume(),
            (Some(o), Some(_)) => o.pause(),
            _ if !self.songs.is_empty() => self.play(self.current.unwrap_or(0)),
            _ => {}
        }
    }

    fn step(&mut self, forward: bool) {
        let count = self.songs.len();
        if count == 0 {
            return;
        }
        if !forward && self.position_ms() > RESTART_MS {
            self.seek(0);
            return;
        }
        let next = match self.current {
            Some(i) if forward => (i + 1) % count,
            Some(i) => (i + count - 1) % count,
            None => 0,
        };
        self.play(next);
    }

    fn seek(&mut self, ms: u64) {
        if let (Some(track), Some(output)) = (&mut self.track, &mut self.output) {
            track.seek_ms(ms);
            output.restart();
        }
    }

    fn keys(&mut self, frame: &Frame) {
        for key in frame.keys.iter().filter(|k| k.pressed) {
            match key.usage {
                USAGE_SPACE => self.toggle(),
                USAGE_RIGHT => self.seek(self.position_ms() + 5000),
                USAGE_LEFT => self.seek(self.position_ms().saturating_sub(5000)),
                _ => {}
            }
        }
    }

    fn songs_list(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        let mut col = Column::new(area, 10);
        let mut header = Row::new(col.next(32), 8);
        ui.heading(header.next(200), tr("Biblioteka"));
        if ui.button(header.from_right(100), tr("Odśwież")) {
            self.songs = library();
            self.current = None;
            self.track = None;
        }
        ui.dim(col.next(18), &trf("{} utworów · ~/Muzyka", &[&format!("{}", self.songs.len())]));
        let list = col.rest();
        if self.songs.is_empty() {
            ui.dim(list, tr("Brak muzyki. Skopiuj pliki WAV lub MP3 do katalogu Muzyka."));
            return;
        }
        let height = self.songs.len() as i32 * ROW;
        self.scroll = (self.scroll - ui.input.scroll * 40).clamp(0, (height - list.h).max(0));
        let clip = ui.canvas.push_clip(list);
        let mut clicked = None;
        for (i, song) in self.songs.iter().enumerate() {
            let r = Rect::new(list.x, list.y + i as i32 * ROW - self.scroll, list.w, ROW - 4);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let resp = ui.interact(child(id("song"), i), r);
            let current = self.current == Some(i);
            let face = if current { p.accent.fade(50) } else if resp.hovered { p.hover } else { p.surface };
            ui.canvas.fill_rounded(r, ui.theme.metrics.radius_small, face);
            let mark = Rect::new(r.x + 10, r.y, 28, r.h);
            if current && self.playing() {
                draw_icon(ui.canvas, Icon::Play, mark.centered(16, 16), p.accent);
            } else {
                ui.text(mark, &format!("{}", i + 1), 12, Weight::Regular, p.text_dim, Align::Center);
            }
            let color = if current { p.accent } else { p.text };
            ui.text(Rect::new(r.x + 46, r.y, r.w - 120, r.h), &song.title, 14, Weight::Medium, color, Align::Left);
            ui.text(Rect::new(r.right() - 70, r.y, 58, r.h), &song.format, 11, Weight::Medium, p.text_dim, Align::Right);
            if resp.clicked {
                clicked = Some(i);
            }
        }
        ui.canvas.restore_clip(clip);
        if let Some(i) = clicked {
            self.play(i);
        }
    }

    fn cover(&self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        let (from, to) = COVERS[self.current.unwrap_or(0) % COVERS.len()];
        ui.canvas.fill_rounded(area, ui.theme.metrics.radius, Paint::Vertical(Color::hex(from), Color::hex(to)));
        let s = area.w.min(area.h) * 2 / 5;
        draw_icon(ui.canvas, Icon::Music, area.centered(s, s), p.on_accent.fade(220));
    }

    fn now_playing(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.panel(area);
        let mut col = Column::new(area.inset(18), 10);
        let cover = col.next((area.w - 36).min(area.h - 250).max(80));
        self.cover(ui, cover);
        let (title, detail) = match self.current {
            Some(i) => (self.songs[i].title.clone(), self.songs[i].format.clone()),
            None => (String::from(tr("Nic nie gra")), String::from(tr("Wybierz utwór z biblioteki"))),
        };
        ui.text(col.next(24), &title, 17, Weight::Bold, p.text, Align::Center);
        ui.text(col.next(18), &detail, 12, Weight::Regular, p.text_dim, Align::Center);

        let total = self.duration_ms() as i32;
        let mut at = self.seeking.unwrap_or(self.position_ms() as i32).min(total);
        if ui.slider(id("position"), col.next(22), &mut at, 0, total.max(1)) {
            self.seeking = Some(at);
        }
        if !ui.input.down {
            if let Some(ms) = self.seeking.take() {
                self.seek(ms as u64);
            }
        }
        let mut times = Row::new(col.next(16), 0);
        let half = times.rest().w / 2;
        ui.text(times.next(half), &clock(at as u64), 11, Weight::Regular, p.text_dim, Align::Left);
        ui.text(times.rest(), &clock(total as u64), 11, Weight::Regular, p.text_dim, Align::Right);

        self.controls(ui, col.next(56));
        self.volume_row(ui, col.next(30));
        if let Some(e) = &self.error {
            ui.text(col.next(34), e, 12, Weight::Medium, Color::hex(0xEF4444), Align::Center);
        }
    }

    fn controls(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        let big = area.h;
        let small = 40;
        let center = area.centered(big, big);
        let prev = Rect::new(center.x - 18 - small, area.y + (big - small) / 2, small, small);
        let next = Rect::new(center.right() + 18, prev.y, small, small);
        if ui.icon_button(id("previous"), prev, Icon::Previous).clicked {
            self.step(false);
        }
        if ui.icon_button(id("next"), next, Icon::Next).clicked {
            self.step(true);
        }
        let resp = ui.interact(id("play"), center);
        let face = if resp.held { p.accent.darken(30) } else if resp.hovered { p.accent.lighten(20) } else { p.accent };
        ui.canvas.fill_circle(center.x + big / 2, center.y + big / 2, big / 2, face);
        let icon = if self.playing() { Icon::Pause } else { Icon::Play };
        draw_icon(ui.canvas, icon, center.centered(big / 2, big / 2), p.on_accent);
        if resp.hovered {
            ui.hand();
        }
        if resp.clicked {
            self.toggle();
        }
    }

    fn volume_row(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        let mut row = Row::new(area, 8);
        if ui.icon_button(id("mute"), row.next(30), Icon::Volume).clicked {
            self.muted = !self.muted;
            sound::set_mute(self.muted);
        }
        let label = if self.muted { String::from(tr("wycisz.")) } else { format!("{}%", self.volume) };
        ui.text(row.from_right(52), &label, 12, Weight::Medium, p.text_dim, Align::Right);
        if ui.slider(id("volume"), row.rest().inset_x(6), &mut self.volume, 0, 100) {
            sound::set_volume(self.volume as u32);
            if self.muted {
                self.muted = false;
                sound::set_mute(false);
            }
        }
    }
}

impl App for Player {
    fn title(&self) -> String {
        match self.current {
            Some(i) if self.track.is_some() => trf("{} — Muzyka", &[&self.songs[i].title]),
            _ => String::from(tr("Muzyka")),
        }
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
        self.keys(frame);
        let body = area.inset(18);
        let side = Rect::new(body.right() - SIDE_W, body.y, SIDE_W, body.h);
        let list = Rect::new(body.x, body.y, body.w - SIDE_W - 18, body.h);
        self.songs_list(ui, list);
        self.now_playing(ui, side);
        Control::Continue
    }

    fn tick(&mut self, _now: u64) -> Control {
        let (Some(track), Some(output)) = (&mut self.track, &mut self.output) else { return Control::Continue };
        if !output.pump(track) {
            match self.current {
                Some(i) if i + 1 < self.songs.len() => self.play(i + 1),
                _ => self.track = None,
            }
            return Control::Redraw;
        }
        let second = self.position_ms() / 1000;
        if second != self.shown_second {
            self.shown_second = second;
            return Control::Redraw;
        }
        Control::Continue
    }

    fn idle_ms(&self) -> u64 {
        if self.playing() { PLAYING_TICK_MS } else { 1000 }
    }
}

fn main() {
    let args = rt::env::args();
    let mut songs: Vec<Song> = args[1..].iter().map(|a| Song::new(rt::fs::absolute(a))).collect();
    if songs.is_empty() {
        songs = library();
    }
    let autoplay = args.len() > 1;
    let mut player = Player::new(songs);
    if autoplay {
        player.play(0);
    }
    sys_app::run(&mut player, 860, 560);
}
