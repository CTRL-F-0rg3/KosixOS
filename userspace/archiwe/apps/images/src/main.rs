#![no_std]
#![no_main]

//! Obrazy: the image viewer. Shows PNG, JPG and other pictures from a
//! folder and sets the one on screen as the desktop wallpaper.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::i18n::{tr, trf};
use sys_app::sys_widgets::icons::Icon;
use sys_app::sys_widgets::{Row, Ui, id};
use sys_app::vise::{Align, Image, Rect, Weight};
use sys_app::{App, Control, Frame};
use sys_wallpaper::{Source, Wallpaper};

rt::entry!(main);

const PICTURES_DIR: &str = "Obrazy";
const TOOLBAR_H: i32 = 64;
const USAGE_RIGHT: u16 = 0x4F;
const USAGE_LEFT: u16 = 0x50;

struct Picture {
    image: Image,
    /// The image scaled for the last viewport it was drawn in.
    scaled: Option<Image>,
}

struct Viewer {
    paths: Vec<String>,
    index: usize,
    picture: Result<Picture, String>,
    status: Option<String>,
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Pictures next to `path`, with the index of `path` among them.
fn siblings(path: &str) -> (Vec<String>, usize) {
    let dir = path.rsplit_once('/').map_or("/", |(d, _)| if d.is_empty() { "/" } else { d });
    let mut paths = sys_wallpaper::scan(dir);
    let index = match paths.iter().position(|p| p == path) {
        Some(i) => i,
        None => {
            paths.insert(0, String::from(path));
            0
        }
    };
    (paths, index)
}

fn load(path: Option<&String>) -> Result<Picture, String> {
    let path = path.ok_or_else(|| String::from(tr("Brak obrazów w katalogu Obrazy.")))?;
    let image = sys_wallpaper::load(path).map_err(|_| trf("Nie można otworzyć {}", &[file_name(path)]))?;
    Ok(Picture { image, scaled: None })
}

impl Viewer {
    fn open(paths: Vec<String>, index: usize) -> Viewer {
        let picture = load(paths.get(index));
        Viewer { paths, index, picture, status: None }
    }

    fn show(&mut self, index: usize) {
        self.index = index;
        self.picture = load(self.paths.get(index));
        self.status = None;
    }

    fn step(&mut self, forward: bool) {
        let count = self.paths.len();
        if count > 1 {
            self.show(if forward { (self.index + 1) % count } else { (self.index + count - 1) % count });
        }
    }

    fn set_wallpaper(&mut self) {
        let Some(path) = self.paths.get(self.index) else { return };
        let wallpaper = Wallpaper { source: Source::File(path.clone()), ..sys_wallpaper::load_config().unwrap_or_default() };
        self.status = Some(match sys_wallpaper::save_user_config(&wallpaper) {
            Ok(()) => String::from(tr("Tapeta ustawiona.")),
            Err(e) => trf("Nie można zapisać tapety: {}", &[e.message()]),
        });
    }

    fn view(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.background.darken(30));
        let picture = match &mut self.picture {
            Ok(picture) => picture,
            Err(message) => {
                ui.text(area, message, 14, Weight::Medium, p.text_dim, Align::Center);
                return;
            }
        };
        let room = area.inset(16);
        let (w, h) = (picture.image.width.max(1), picture.image.height.max(1));
        let scale_w = (room.w as i64 * 1000 / w as i64).min(room.h as i64 * 1000 / h as i64).min(1000);
        let (fit_w, fit_h) = ((w as i64 * scale_w / 1000).max(1) as i32, (h as i64 * scale_w / 1000).max(1) as i32);
        if picture.scaled.as_ref().is_none_or(|s| (s.width, s.height) != (fit_w, fit_h)) {
            picture.scaled = Some(sys_wallpaper::fit::resize(&picture.image, fit_w, fit_h));
        }
        let shown = room.centered(fit_w, fit_h);
        if let Some(scaled) = &picture.scaled {
            ui.canvas.blit(scaled, shown.x, shown.y);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        let mut row = Row::new(area.inset_x(16).centered(area.w - 32, 40), 8);
        if ui.icon_button(id("previous"), row.next(40), Icon::ChevronLeft).clicked {
            self.step(false);
        }
        if ui.icon_button(id("next"), row.next(40), Icon::ChevronRight).clicked {
            self.step(true);
        }
        let can_set = self.picture.is_ok();
        if can_set && ui.primary(row.from_right(180), tr("Ustaw jako tapetę")) {
            self.set_wallpaper();
        }
        let info = row.rest().inset_x(8);
        let (name, detail) = match (self.paths.get(self.index), &self.picture) {
            (Some(path), Ok(pic)) => (file_name(path), format!("{}×{} · {} / {}", pic.image.width, pic.image.height, self.index + 1, self.paths.len())),
            (Some(path), Err(_)) => (file_name(path), format!("{} / {}", self.index + 1, self.paths.len())),
            (None, _) => ("", String::new()),
        };
        let detail = self.status.clone().unwrap_or(detail);
        ui.text(Rect::new(info.x, info.y, info.w, 22), name, 14, Weight::Medium, p.text, Align::Left);
        let color = if self.status.is_some() { p.accent } else { p.text_dim };
        ui.text(Rect::new(info.x, info.y + 22, info.w, 18), &detail, 12, Weight::Regular, color, Align::Left);
    }
}

impl App for Viewer {
    fn title(&self) -> String {
        match self.paths.get(self.index) {
            Some(path) => trf("{} — Obrazy", &[file_name(path)]),
            None => String::from(tr("Obrazy")),
        }
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
        for key in frame.keys.iter().filter(|k| k.pressed) {
            match key.usage {
                USAGE_RIGHT => self.step(true),
                USAGE_LEFT => self.step(false),
                _ => {}
            }
        }
        let view = Rect::new(area.x, area.y, area.w, area.h - TOOLBAR_H);
        self.view(ui, view);
        self.toolbar(ui, Rect::new(area.x, view.bottom(), area.w, TOOLBAR_H));
        Control::Continue
    }
}

fn main() {
    let args = rt::env::args();
    let (paths, index) = match args.get(1) {
        Some(arg) => siblings(&rt::fs::absolute(arg)),
        None => {
            let home = rt::env::var("HOME").unwrap_or_default();
            (sys_wallpaper::scan(&format!("{home}/{PICTURES_DIR}")), 0)
        }
    };
    let mut viewer = Viewer::open(paths, index);
    sys_app::run(&mut viewer, 960, 680);
}
