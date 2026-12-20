use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::i18n::{tr, trf};
use sys_app::sys_widgets::{Column, Row, Ui, child, id};
use sys_app::vise::{Align, Color, Image, Rect, Weight};
use sys_wallpaper::{Fit, Source, Wallpaper};

const PATTERNS: [(&str, &str); 8] = [
    ("Mgławica", "nebula: 3"),
    ("Mgławica (inna)", "nebula: 11"),
    ("Nocne niebo", "night: 21"),
    ("Siatka fioletowa", "mesh: #1b1035 #3b1d6e #0e3b4a #120b24"),
    ("Głębia oceanu", "linear: #0f2027 #2c5364 160"),
    ("Poświata", "radial: #44337a #0b0a18"),
    ("Grafit", "solid: #1e1f26"),
    ("Śnieg", "solid: #e8e8ee"),
];

const IMAGE_DIRS: [&str; 4] = ["Obrazy", "Pobrane", "Pulpit", "Obrazy/Tapety"];
const SHARED_DIR: &str = "/usr/share/wallpapers";

const THUMB_W: i32 = 152;
const THUMB_H: i32 = 95;
const GAP: i32 = 12;
const LABEL_H: i32 = 20;
const PREVIEW_W: i32 = 240;

const FITS: [(Fit, &str); 5] = [(Fit::Fill, "Wypełnij"), (Fit::Fit, "Dopasuj"), (Fit::Stretch, "Rozciągnij"), (Fit::Center, "Wyśrodkuj"), (Fit::Tile, "Kafelki")];

struct Entry {
    name: String,
    source: Source,
    thumb: Option<Option<Image>>,
}

impl Entry {
    fn is_file(&self) -> bool {
        matches!(self.source, Source::File(_))
    }
}

pub struct WallpaperPage {
    entries: Vec<Entry>,
    selected: usize,
    scroll: i32,
    current: Wallpaper,
    screen: (i32, i32),
    preview: Option<(usize, Fit, u8, i32, Image)>,
}

fn image_dirs() -> Vec<String> {
    let home = rt::env::var("HOME").filter(|h| !h.is_empty() && *h != "/");
    let mut dirs: Vec<String> = home.map(|h| IMAGE_DIRS.iter().map(|d| format!("{h}/{d}")).collect()).unwrap_or_default();
    dirs.push(String::from(SHARED_DIR));
    dirs
}

fn file_name(path: &str) -> String {
    String::from(path.rsplit('/').next().unwrap_or(path))
}

impl WallpaperPage {
    pub fn load(screen: (i32, i32)) -> WallpaperPage {
        let mut entries: Vec<Entry> = PATTERNS.iter().filter_map(|(name, spec)| Some(Entry { name: String::from(tr(name)), source: Source::parse(spec)?, thumb: None })).collect();
        for dir in image_dirs() {
            for path in sys_wallpaper::scan(&dir) {
                entries.push(Entry { name: file_name(&path), source: Source::File(path), thumb: None });
            }
        }
        let current = sys_wallpaper::load_config().unwrap_or_default();
        let selected = entries.iter().position(|e| e.source == current.source).unwrap_or_else(|| {
            entries.push(Entry { name: String::from(tr("Obecna tapeta")), source: current.source.clone(), thumb: None });
            entries.len() - 1
        });
        WallpaperPage { entries, selected, scroll: 0, current, screen, preview: None }
    }

    /// Renders one missing thumbnail per call, so the page opens at once
    /// and fills in while the user looks at it.
    pub fn tick(&mut self) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|e| e.thumb.is_none()) else { return false };
        let wp = Wallpaper { source: entry.source.clone(), fit: Fit::Fill, ..Wallpaper::default() };
        entry.thumb = Some(wp.render(THUMB_W, THUMB_H).ok());
        true
    }

    fn chosen(&self) -> Wallpaper {
        let source = self.entries.get(self.selected).map_or_else(|| self.current.source.clone(), |e| e.source.clone());
        Wallpaper { source, ..self.current.clone() }
    }

    fn preview_size(&self) -> (i32, i32) {
        let (w, h) = self.screen;
        (PREVIEW_W, (PREVIEW_W * h / w.max(1)).max(1))
    }

    fn preview(&mut self) -> Option<&Image> {
        let key = (self.selected, self.current.fit, self.current.dim, self.current.blur);
        let stale = self.preview.as_ref().is_none_or(|p| (p.0, p.1, p.2, p.3) != key);
        if stale {
            let (pw, ph) = self.preview_size();
            let (sw, sh) = self.screen;
            let mut wp = self.chosen();
            if let Source::File(path) = &wp.source
                && let Ok(img) = sys_wallpaper::load(path)
            {
                let scaled = sys_wallpaper::fit::fit(&img, sw, sh, wp.fit, wp.background);
                wp = Wallpaper { source: Source::Solid(Color::BLACK), ..wp };
                let small = sys_wallpaper::fit::resize(&scaled, pw, ph);
                self.preview = Some((key.0, key.1, key.2, key.3, finish(small, &wp)));
                return self.preview.as_ref().map(|p| &p.4);
            }
            let img = wp.render(pw, ph).ok()?;
            self.preview = Some((key.0, key.1, key.2, key.3, img));
        }
        self.preview.as_ref().map(|p| &p.4)
    }

    pub fn draw(&mut self, ui: &mut Ui, mut col: Column) -> Option<String> {
        ui.heading(col.next(32), tr("Tapeta"));
        ui.dim(col.next(20), tr("Wzory systemu oraz obrazy PNG i JPG z folderów Obrazy, Pobrane i Pulpit."));
        col.skip(6);
        let rest = col.rest();
        let grid_w = rest.w - PREVIEW_W - 24;
        let grid_h = rest.h - 170;
        self.grid(ui, Rect::new(rest.x, rest.y, grid_w, grid_h));
        let side = Rect::new(rest.x + grid_w + 24, rest.y, PREVIEW_W, rest.h);
        self.side_panel(ui, side);
        let mut below = Column::new(Rect::new(rest.x, rest.y + grid_h + 10, grid_w, 160), 6);
        self.controls(ui, &mut below)
    }

    fn grid(&mut self, ui: &mut Ui, area: Rect) {
        let columns = ((area.w + GAP) / (THUMB_W + GAP)).max(1) as usize;
        let row_h = THUMB_H + LABEL_H + GAP;
        let rows = self.entries.len().div_ceil(columns) as i32;
        let max_scroll = (rows * row_h - area.h).max(0);
        if ui.input.inside && area.contains(ui.input.x, ui.input.y) && ui.input.scroll != 0 {
            self.scroll = (self.scroll + ui.input.scroll * row_h / 2).clamp(0, max_scroll);
        }
        let p = ui.theme.palette;
        let radius = ui.theme.metrics.radius_small;
        let mut picked = None;
        for (i, entry) in self.entries.iter().enumerate() {
            let (cx, cy) = ((i % columns) as i32, (i / columns) as i32);
            let tile = Rect::new(area.x + cx * (THUMB_W + GAP), area.y + cy * row_h - self.scroll, THUMB_W, THUMB_H);
            if tile.bottom() + LABEL_H < area.y || tile.y > area.bottom() {
                continue;
            }
            let hit = ui.interact(child(id("wallpaper.tile"), i), tile.intersect(&area));
            if hit.pressed {
                picked = Some(i);
            }
            ui.canvas.clipped(area, |c| {
                match &entry.thumb {
                    Some(Some(img)) => c.blit(img, tile.x, tile.y),
                    _ => c.fill_rounded(tile, radius, p.surface_alt),
                }
                let label = Rect::new(tile.x, tile.bottom() + 2, tile.w, LABEL_H);
                c.text_aligned(label, &entry.name, 12, Weight::Regular, p.text_dim, Align::Center);
                if i == self.selected {
                    c.stroke_rounded(tile.outset(3), radius, 3, p.accent);
                } else if hit.hovered {
                    c.stroke_rounded(tile.outset(2), radius, 1, p.text_dim);
                }
            });
            if matches!(entry.thumb, Some(None)) {
                ui.text(tile, tr("nie można odczytać"), 11, Weight::Regular, p.danger, Align::Center);
            }
        }
        if let Some(i) = picked {
            self.selected = i;
        }
    }

    fn side_panel(&mut self, ui: &mut Ui, area: Rect) {
        let mut col = Column::new(area, 6);
        ui.label(col.next(22), tr("Podgląd ekranu"));
        let (pw, ph) = self.preview_size();
        let frame = col.next(ph);
        if let Some(img) = self.preview() {
            ui.canvas.blit(img, frame.x, frame.y);
        }
        ui.canvas.stroke_rounded(Rect::new(frame.x, frame.y, pw, ph).outset(1), 4, 1, ui.theme.palette.border);
        col.skip(4);
        let name = self.entries.get(self.selected).map_or("", |e| e.name.as_str());
        ui.dim(col.next(20), name);
        let (sw, sh) = self.screen;
        ui.dim(col.next(20), &trf("Ekran: {}×{}", &[&format!("{sw}"), &format!("{sh}")]));
    }

    fn controls(&mut self, ui: &mut Ui, col: &mut Column) -> Option<String> {
        let is_file = self.entries.get(self.selected).is_some_and(Entry::is_file);
        if is_file {
            let row_rect = col.next(34);
            let width = (row_rect.w - 6 * (FITS.len() as i32 - 1)) / FITS.len() as i32;
            let mut row = Row::new(row_rect, 6);
            for (i, (fit, name)) in FITS.iter().enumerate() {
                if ui.button_with(child(id("wallpaper.fit"), i), row.next(width), tr(name), self.current.fit == *fit).clicked {
                    self.current.fit = *fit;
                }
            }
        }
        let mut row = Row::new(col.next(48), 24);
        let mut dim = self.current.dim as i32;
        let mut blur = self.current.blur;
        let left = row.next(200);
        let right = row.next(200);
        ui.dim(left.with_h(18), &trf("Przyciemnienie: {}%", &[&format!("{}", dim * 100 / 255)]));
        ui.slider(id("wallpaper.dim"), Rect::new(left.x, left.y + 20, left.w, 26), &mut dim, 0, 200);
        ui.dim(right.with_h(18), &trf("Rozmycie: {} px", &[&format!("{blur}")]));
        ui.slider(id("wallpaper.blur"), Rect::new(right.x, right.y + 20, right.w, 26), &mut blur, 0, 40);
        self.current.dim = dim as u8;
        self.current.blur = blur;
        col.skip(6);
        if ui.primary(col.next(36).with_w(180), tr("Ustaw tapetę")) {
            let wp = self.chosen();
            return Some(match sys_wallpaper::save_user_config(&wp) {
                Ok(()) => {
                    self.current = wp;
                    String::from(tr("Tapeta ustawiona."))
                }
                Err(e) => trf("Nie można zapisać tapety: {}", &[e.message()]),
            });
        }
        None
    }
}

fn finish(mut img: Image, wp: &Wallpaper) -> Image {
    if wp.blur > 0 {
        sys_app::vise::blur::box_blur(&mut img, (wp.blur / 6).max(1), 3);
    }
    if wp.dim > 0 {
        sys_wallpaper::darken(&mut img, wp.dim);
    }
    img
}
