use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vise::{Canvas, Color, Rect, Weight, vise};

use super::{Action, App, AppKind, Ctx, Pointer, Power};
use crate::config::Prefs;
use crate::icons::{self, Glyph};
use crate::input::{Key, KeyEvent};
use crate::theme::{ACCENTS, PALETTES, Palette};
use crate::ui::{self, TextField};

const SIDEBAR: i32 = 196;
const HEADER: i32 = 78;
const ROW_H: i32 = 56;
const THEMES_H: i32 = 128;
const CONTROL_W: i32 = 262;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Theme,
    Accent,
    Opacity,
    Blur,
    Radius,
    Gaps,
    Stars,
    Animations,
    Shadows,
    Tiling,
    Buttons,
    Seconds,
    Date,
    DockIcon,
    Layout,
    RepeatDelay,
    RepeatRate,
    Speed,
    Natural,
    DoubleClick,
    User,
    Hostname,
    Timezone,
    Power,
}

enum Control {
    Slider(i32, i32),
    Toggle,
    Choice(&'static [&'static str]),
    Text,
    Swatches,
    Themes,
    Actions(&'static [&'static str]),
}

struct Category {
    name: &'static str,
    about: &'static str,
    glyph: Glyph,
    fields: &'static [(Field, &'static str, &'static str)],
}

const CATEGORIES: [Category; 8] = [
    Category {
        name: "Wygląd",
        about: "Motyw, kolory i szkło okien",
        glyph: Glyph::Picture,
        fields: &[
            (Field::Theme, "Motyw", ""),
            (Field::Accent, "Kolor akcentu", "Zaznaczenia, suwaki i aktywne elementy"),
            (Field::Opacity, "Przezroczystość okien", "Krycie szklanego tła okien i panelu"),
            (Field::Blur, "Rozmycie tła", "Siła efektu matowego szkła"),
            (Field::Radius, "Zaokrąglenie rogów", "Promień narożników okien"),
        ],
    },
    Category {
        name: "Pulpit",
        about: "Tapeta i efekty",
        glyph: Glyph::Desktop,
        fields: &[
            (Field::Stars, "Gwiazdy na tapecie", "Liczba gwiazd na nocnym niebie"),
            (Field::Animations, "Animacje", "Płynne otwieranie, zamykanie i przesuwanie okien"),
            (Field::Shadows, "Cienie okien", "Miękki cień pod oknami"),
        ],
    },
    Category {
        name: "Okna",
        about: "Zarządzanie oknami i kafelkowanie",
        glyph: Glyph::Tiles,
        fields: &[
            (Field::Tiling, "Kafelkowanie", "Automatyczny podział ekranu na bieżącym obszarze"),
            (Field::Gaps, "Odstępy", "Przerwa między kafelkami i krawędzią ekranu"),
            (Field::Buttons, "Przyciski okna", "Strona paska tytułu z przyciskami"),
        ],
    },
    Category {
        name: "Panel",
        about: "Górny pasek i zegar",
        glyph: Glyph::Clock,
        fields: &[
            (Field::Seconds, "Sekundy w zegarze", "Zegar odświeża się co sekundę"),
            (Field::Date, "Data w panelu", "Dzień tygodnia i data obok godziny"),
            (Field::Timezone, "Strefa czasowa", "Przesunięcie względem UTC"),
        ],
    },
    Category {
        name: "Dok",
        about: "Pasek aplikacji",
        glyph: Glyph::Grid,
        fields: &[(Field::DockIcon, "Rozmiar ikon", "Wielkość kafelków w doku")],
    },
    Category {
        name: "Klawiatura",
        about: "Układ i powtarzanie klawiszy",
        glyph: Glyph::Document,
        fields: &[
            (Field::Layout, "Układ", "Polski programisty dodaje znaki z AltGr"),
            (Field::RepeatDelay, "Opóźnienie powtarzania", "Czas do pierwszego powtórzenia"),
            (Field::RepeatRate, "Szybkość powtarzania", "Liczba powtórzeń na sekundę"),
        ],
    },
    Category {
        name: "Mysz",
        about: "Wskaźnik i przewijanie",
        glyph: Glyph::Forward,
        fields: &[
            (Field::Speed, "Szybkość wskaźnika", "Dotyczy myszy względnej"),
            (Field::Natural, "Naturalne przewijanie", "Treść podąża za ruchem palców"),
            (Field::DoubleClick, "Podwójne kliknięcie", "Maksymalny odstęp między kliknięciami"),
        ],
    },
    Category {
        name: "System",
        about: "Nazwa komputera, użytkownik i zasilanie",
        glyph: Glyph::Power,
        fields: &[
            (Field::User, "Użytkownik", "Nazwa widoczna w terminalu i na ekranie blokady"),
            (Field::Hostname, "Nazwa komputera", "Zapisywana też w sys:hostname"),
            (Field::Power, "Zasilanie", "Dane są synchronizowane przed wyłączeniem"),
        ],
    },
];

fn control(f: Field) -> Control {
    match f {
        Field::Theme => Control::Themes,
        Field::Accent => Control::Swatches,
        Field::Opacity => Control::Slider(30, 100),
        Field::Blur => Control::Slider(0, 60),
        Field::Radius => Control::Slider(0, 24),
        Field::Gaps => Control::Slider(0, 32),
        Field::Stars => Control::Slider(0, 1000),
        Field::DockIcon => Control::Slider(32, 64),
        Field::RepeatDelay => Control::Slider(150, 1000),
        Field::RepeatRate => Control::Slider(5, 60),
        Field::Speed => Control::Slider(25, 300),
        Field::DoubleClick => Control::Slider(200, 800),
        Field::Timezone => Control::Slider(-12, 14),
        Field::Animations | Field::Shadows | Field::Tiling | Field::Seconds | Field::Date | Field::Natural => Control::Toggle,
        Field::Buttons => Control::Choice(&["Po lewej", "Po prawej"]),
        Field::Layout => Control::Choice(&["Polski", "Angielski (US)"]),
        Field::User | Field::Hostname => Control::Text,
        Field::Power => Control::Actions(&["Uruchom ponownie", "Wyłącz"]),
    }
}

fn live(f: Field) -> bool {
    !matches!(f, Field::Blur | Field::Stars)
}

fn get(f: Field, p: &Prefs, ctx: &Ctx) -> i32 {
    let t = &p.theme;
    match f {
        Field::Theme => t.index() as i32,
        Field::Accent => ACCENTS.iter().position(|a| *a == t.accent).map(|i| i as i32).unwrap_or(-1),
        Field::Opacity => t.opacity as i32,
        Field::Blur => t.blur,
        Field::Radius => t.radius,
        Field::Gaps => t.gaps,
        Field::Stars => p.stars as i32,
        Field::Animations => p.animations as i32,
        Field::Shadows => p.shadows as i32,
        Field::Tiling => ctx.tiling as i32,
        Field::Buttons => p.buttons_right as i32,
        Field::Seconds => p.clock_seconds as i32,
        Field::Date => p.clock_date as i32,
        Field::DockIcon => p.dock_icon,
        Field::Layout => !p.polish_layout as i32,
        Field::RepeatDelay => p.repeat_delay as i32,
        Field::RepeatRate => p.repeat_rate as i32,
        Field::Speed => p.pointer_speed,
        Field::Natural => p.natural_scroll as i32,
        Field::DoubleClick => p.double_click as i32,
        Field::Timezone => p.timezone.div_euclid(60),
        Field::User | Field::Hostname | Field::Power => 0,
    }
}

fn set(f: Field, p: &mut Prefs, v: i32) {
    let t = &mut p.theme;
    match f {
        Field::Opacity => t.opacity = v.clamp(30, 100) as u8,
        Field::Blur => t.blur = v,
        Field::Radius => t.radius = v,
        Field::Gaps => t.gaps = v,
        Field::Stars => p.stars = v as u32,
        Field::Animations => p.animations = v != 0,
        Field::Shadows => p.shadows = v != 0,
        Field::Buttons => p.buttons_right = v != 0,
        Field::Seconds => p.clock_seconds = v != 0,
        Field::Date => p.clock_date = v != 0,
        Field::DockIcon => p.dock_icon = v,
        Field::Layout => p.polish_layout = v == 0,
        Field::RepeatDelay => p.repeat_delay = v as u64,
        Field::RepeatRate => p.repeat_rate = v as u64,
        Field::Speed => p.pointer_speed = v,
        Field::Natural => p.natural_scroll = v != 0,
        Field::DoubleClick => p.double_click = v as u64,
        Field::Timezone => p.timezone = v * 60,
        Field::Theme | Field::Accent | Field::Tiling | Field::User | Field::Hostname | Field::Power => {}
    }
}

fn shown(f: Field, v: i32) -> String {
    match f {
        Field::Opacity | Field::Speed => format!("{v}%"),
        Field::Blur | Field::Radius | Field::Gaps | Field::DockIcon => format!("{v} px"),
        Field::RepeatDelay | Field::DoubleClick => format!("{v} ms"),
        Field::RepeatRate => format!("{v}/s"),
        Field::Timezone if v >= 0 => format!("UTC+{v}"),
        Field::Timezone => format!("UTC{v}"),
        _ => format!("{v}"),
    }
}

fn text_value(f: Field, p: &Prefs) -> &str {
    match f {
        Field::User => &p.user,
        _ => &p.hostname,
    }
}

struct Row {
    field: Field,
    label: &'static str,
    hint: &'static str,
    rect: Rect,
    control: Rect,
}

pub struct Settings {
    category: usize,
    hover_category: Option<usize>,
    drag: Option<Field>,
    preview: Option<(Field, i32)>,
    editing: Option<(Field, TextField)>,
    scroll: i32,
}

impl Settings {
    pub fn new(_ctx: &Ctx) -> Self {
        Settings { category: 0, hover_category: None, drag: None, preview: None, editing: None, scroll: 0 }
    }

    fn category_rects(area: Rect) -> Vec<Rect> {
        (0..CATEGORIES.len()).map(|i| Rect::new(area.x + 10, area.y + 44 + i as i32 * 34, SIDEBAR - 20, 30)).collect()
    }

    fn content(area: Rect) -> Rect {
        Rect::new(area.x + SIDEBAR, area.y, area.w - SIDEBAR, area.h)
    }

    fn rows(&self, area: Rect) -> Vec<Row> {
        let content = Self::content(area);
        let mut y = content.y + HEADER - self.scroll;
        let mut out = Vec::new();
        for &(field, label, hint) in CATEGORIES[self.category].fields {
            let c = control(field);
            let h = if matches!(c, Control::Themes) { THEMES_H } else { ROW_H };
            let rect = Rect::new(content.x + 20, y, content.w - 40, h);
            let right = rect.right() - 14;
            let control = match c {
                Control::Slider(..) => Rect::new(right - CONTROL_W, y + (h - 22) / 2, CONTROL_W - 70, 22),
                Control::Toggle => Rect::new(right - 46, y + (h - 24) / 2, 46, 24),
                Control::Choice(_) | Control::Text | Control::Actions(_) => Rect::new(right - CONTROL_W, y + (h - 32) / 2, CONTROL_W, 32),
                Control::Swatches => Rect::new(right - ACCENTS.len() as i32 * 34 + 10, y + (h - 24) / 2, ACCENTS.len() as i32 * 34 - 10, 24),
                Control::Themes => Rect::new(rect.x + 14, y + 38, rect.w - 28, 74),
            };
            out.push(Row { field, label, hint, rect, control });
            y += h + 8;
        }
        out
    }

    fn content_height(&self) -> i32 {
        CATEGORIES[self.category].fields.iter().map(|f| if matches!(control(f.0), Control::Themes) { THEMES_H + 8 } else { ROW_H + 8 }).sum::<i32>() + HEADER + 12
    }

    fn segments(r: Rect, n: usize) -> Vec<Rect> {
        let n = n as i32;
        let gap = 6;
        let w = (r.w - gap * (n - 1)) / n;
        (0..n).map(|i| Rect::new(r.x + i * (w + gap), r.y, w, r.h)).collect()
    }

    fn swatches(r: Rect) -> Vec<Rect> {
        (0..ACCENTS.len() as i32).map(|i| Rect::new(r.x + i * 34, r.y, 24, 24)).collect()
    }

    fn previews(r: Rect) -> Vec<Rect> {
        Self::segments(Rect::new(r.x, r.y, r.w, r.h - 22), PALETTES.len())
    }

    fn commit(&mut self, field: Field, v: i32, ctx: &mut Ctx) {
        let mut prefs = ctx.prefs.clone();
        set(field, &mut prefs, v);
        ctx.act(Action::Prefs(Box::new(prefs)));
    }

    fn slide(&mut self, row: &Row, x: i32, release: bool, ctx: &mut Ctx) {
        let Control::Slider(min, max) = control(row.field) else { return };
        let v = min + ui::slider_value(row.control, x, max - min);
        if live(row.field) || release {
            self.preview = None;
            if get(row.field, ctx.prefs, ctx) != v {
                self.commit(row.field, v, ctx);
            }
        } else {
            self.preview = Some((row.field, v));
        }
    }

    fn finish_edit(&mut self, ctx: &mut Ctx) {
        let Some((field, text)) = self.editing.take() else { return };
        let value = text.text.trim();
        if value.is_empty() || value.len() > 32 || value.contains(char::is_whitespace) {
            ctx.act(Action::Notify(String::from("Nazwa musi mieć 1–32 znaki bez spacji")));
            return;
        }
        let mut prefs = ctx.prefs.clone();
        match field {
            Field::User => prefs.user = value.into(),
            _ => prefs.hostname = value.into(),
        }
        ctx.act(Action::Prefs(Box::new(prefs)));
    }

    fn click(&mut self, row: &Row, x: i32, y: i32, ctx: &mut Ctx) -> bool {
        match control(row.field) {
            Control::Slider(..) if row.control.outset(8).contains(x, y) => {
                self.drag = Some(row.field);
                self.slide(row, x, false, ctx);
            }
            Control::Toggle if row.control.outset(6).contains(x, y) => {
                if row.field == Field::Tiling {
                    ctx.act(Action::SetTiling(!ctx.tiling));
                } else {
                    let v = get(row.field, ctx.prefs, ctx);
                    self.commit(row.field, 1 - v, ctx);
                }
            }
            Control::Choice(opts) => {
                let Some(i) = Self::segments(row.control, opts.len()).iter().position(|s| s.contains(x, y)) else { return false };
                self.commit(row.field, i as i32, ctx);
            }
            Control::Actions(opts) => match Self::segments(row.control, opts.len()).iter().position(|s| s.contains(x, y)) {
                Some(0) => ctx.act(Action::Power(Power::Reboot)),
                Some(_) => ctx.act(Action::Power(Power::Off)),
                None => return false,
            },
            Control::Text if row.control.contains(x, y) => {
                let mut f = TextField::default();
                f.set(text_value(row.field, ctx.prefs));
                self.editing = Some((row.field, f));
            }
            Control::Swatches => {
                let Some(i) = Self::swatches(row.control).iter().position(|s| s.outset(4).contains(x, y)) else { return false };
                ctx.act(Action::SetAccent(ACCENTS[i]));
            }
            Control::Themes => {
                let Some(i) = Self::previews(row.control).iter().position(|s| s.contains(x, y)) else { return false };
                ctx.act(Action::SetTheme(i));
            }
            _ => return false,
        }
        true
    }
}

fn theme_preview(c: &mut Canvas, r: Rect, p: &Palette, selected: bool, accent: Color) {
    let win = Rect::new(r.x + r.w / 5, r.y + r.h / 4, r.w * 3 / 5, r.h / 2);
    vise! { c =>
        rect(r) { radius: 10; gradient: p.sky_mid, p.sky_bottom; }
        circle(r.right() - 14, r.y + 12, 5) { fill: p.moon; }
        rect(Rect::new(r.x, r.bottom() - 14, r.w, 14)) { radii: 0, 0, 10, 10; fill: p.hills_near; }
        rect(win) { radius: 5; fill: p.glass.with_alpha(220); border: 1, p.border; }
        rect(Rect::new(win.x + 6, win.y + 6, win.w / 3, 4)) { radius: 2; fill: p.accent; }
        rect(Rect::new(win.x + 6, win.y + 14, win.w / 2, 3)) { radius: 1; fill: p.text_faint; }
        if selected {
            rect(r.outset(3)) { radius: 13; border: 2, accent; }
        }
    }
}

impl App for Settings {
    fn kind(&self) -> AppKind {
        AppKind::Settings
    }

    fn title(&self) -> String {
        format!("Ustawienia — {}", CATEGORIES[self.category].name)
    }

    fn default_size(&self) -> (i32, i32) {
        (760, 500)
    }

    fn min_size(&self) -> (i32, i32) {
        (640, 380)
    }

    fn menus(&self) -> &'static [&'static str] {
        &["Plik", "Widok", "Okno"]
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        let t = ctx.theme;
        let p = t.palette;
        let sidebar = Rect::new(area.x, area.y, SIDEBAR, area.h);
        let cats = Self::category_rects(area);
        let content = Self::content(area);
        let cat = &CATEGORIES[self.category];
        vise! { c =>
            rect(sidebar) { radii: 0, 0, 0, t.radius; fill: p.surface; }
            rect(Rect::new(sidebar.right() - 1, sidebar.y, 1, sidebar.h)) { fill: p.border; }
            text("USTAWIENIA") { at: area.x + 20, area.y + 16; size: 10; weight: bold; color: p.text_faint; }
            for (i, r) in cats.iter().enumerate() {
                let active = i == self.category;
                if active {
                    rect(*r) { radius: 8; fill: t.accent_soft(); }
                } else if self.hover_category == Some(i) {
                    rect(*r) { radius: 8; fill: p.surface_hover; }
                }
                {
                    icons::draw_glyph(c, CATEGORIES[i].glyph, Rect::new(r.x + 9, r.y + 6, 18, 18), if active { t.accent.lighten(60) } else { p.text_dim });
                }
                text(CATEGORIES[i].name) { at: r.x + 36, r.y + 6; size: 13; weight: if active { Weight::Medium } else { Weight::Regular }; color: p.text; }
            }
        }
        let rows = self.rows(area);
        let prefs = ctx.prefs;
        c.clipped(content, |c| {
            vise! { c =>
                text(cat.name) { at: content.x + 24, content.y + 18 - self.scroll; size: 20; weight: bold; color: p.text; }
                text(cat.about) { at: content.x + 24, content.y + 46 - self.scroll; size: 12; color: p.text_dim; }
            }
            for row in rows.iter() {
                if !row.rect.intersects(&content) {
                    continue;
                }
                let r = row.rect;
                let label_y = if row.hint.is_empty() || matches!(control(row.field), Control::Themes) { r.y + 10 } else { r.y + 9 };
                vise! { c =>
                    rect(r) { radius: 12; fill: p.surface; border: 1, p.border.fade(130); }
                    text(row.label) { at: r.x + 16, label_y; size: 13; weight: medium; color: p.text; }
                    if !row.hint.is_empty() && !matches!(control(row.field), Control::Themes) {
                        text(row.hint) { at: r.x + 16, r.y + 29; size: 11; color: p.text_faint; max_width: row.control.x - r.x - 28; }
                    }
                }
                let value = match self.preview {
                    Some((f, v)) if f == row.field => v,
                    _ => get(row.field, prefs, ctx),
                };
                match control(row.field) {
                    Control::Slider(min, max) => {
                        ui::slider(c, row.control, value - min, max - min, t);
                        let label = shown(row.field, value);
                        vise! { c =>
                            text(&label) { inside: Rect::new(row.control.right() + 8, row.control.y, 62, row.control.h); align: right; size: 12; color: p.text_dim; }
                        }
                    }
                    Control::Toggle => ui::toggle(c, row.control, value != 0, t),
                    Control::Choice(opts) | Control::Actions(opts) => {
                        let actions = matches!(control(row.field), Control::Actions(_));
                        for (i, s) in Self::segments(row.control, opts.len()).iter().enumerate() {
                            let on = !actions && i as i32 == value;
                            let danger = actions && i == opts.len() - 1;
                            let (bg, fg) = if on {
                                (t.accent, t.on_accent())
                            } else if danger {
                                (p.close.with_alpha(60), p.text)
                            } else {
                                (p.surface_hover, p.text)
                            };
                            vise! { c =>
                                rect(*s) { radius: 8; fill: bg; border: 1, p.border.fade(150); }
                                text(opts[i]) { inside: *s; align: center; size: 12; weight: medium; color: fg; max_width: s.w - 8; }
                            }
                        }
                    }
                    Control::Text => {
                        let editing = self.editing.as_ref().filter(|e| e.0 == row.field);
                        let box_r = row.control;
                        vise! { c =>
                            rect(box_r) { radius: 8; fill: p.surface_hover; border: if editing.is_some() { 2 } else { 1 }, if editing.is_some() { t.accent } else { p.border }; }
                        }
                        match editing {
                            Some((_, f)) => {
                                f.draw(c, box_r.x + 10, box_r.y + 8, 13, p.text, Some(t.accent.lighten(40)));
                            }
                            None => {
                                let v = text_value(row.field, prefs);
                                vise! { c =>
                                    text(v) { at: box_r.x + 10, box_r.y + 8; size: 13; color: p.text; }
                                }
                            }
                        }
                    }
                    Control::Swatches => {
                        for (i, s) in Self::swatches(row.control).iter().enumerate() {
                            let col = ACCENTS[i];
                            vise! { c =>
                                circle(s.x + s.w / 2, s.y + s.h / 2, s.w / 2) { fill: col; border: 1, Color::WHITE.with_alpha(70); }
                                if i as i32 == value {
                                    circle(s.x + s.w / 2, s.y + s.h / 2, s.w / 2 + 4) { border: 2, col; }
                                    circle(s.x + s.w / 2, s.y + s.h / 2, 3) { fill: Color::WHITE; }
                                }
                            }
                        }
                    }
                    Control::Themes => {
                        for (i, s) in Self::previews(row.control).iter().enumerate() {
                            theme_preview(c, *s, PALETTES[i], i as i32 == value, t.accent);
                            vise! { c =>
                                text(PALETTES[i].name) { inside: Rect::new(s.x, s.bottom() + 4, s.w, 18); align: center; size: 12; color: if i as i32 == value { p.text } else { p.text_dim }; }
                            }
                        }
                    }
                }
            }
        });
        ui::scrollbar(c, content, self.scroll, self.content_height(), t);
    }

    fn pointer(&mut self, ev: Pointer, area: Rect, ctx: &mut Ctx) -> bool {
        let cats = Self::category_rects(area);
        match ev {
            Pointer::Down { x, y, .. } => {
                if let Some(i) = cats.iter().position(|r| r.contains(x, y)) {
                    self.finish_edit(ctx);
                    self.category = i;
                    self.scroll = 0;
                    return true;
                }
                let rows = self.rows(area);
                let hit = rows.iter().find(|r| r.rect.contains(x, y));
                if self.editing.as_ref().is_some_and(|e| hit.is_none_or(|r| r.field != e.0)) {
                    self.finish_edit(ctx);
                }
                match hit {
                    Some(row) => {
                        self.click(row, x, y, ctx);
                        true
                    }
                    None => false,
                }
            }
            Pointer::Move { x, y, held } => {
                if held && let Some(f) = self.drag {
                    if let Some(row) = self.rows(area).into_iter().find(|r| r.field == f) {
                        self.slide(&row, x, false, ctx);
                    }
                    return true;
                }
                let h = cats.iter().position(|r| r.contains(x, y));
                let changed = h != self.hover_category;
                self.hover_category = h;
                changed
            }
            Pointer::Up { x, .. } => {
                let Some(f) = self.drag.take() else { return false };
                if let Some(row) = self.rows(area).into_iter().find(|r| r.field == f) {
                    self.slide(&row, x, true, ctx);
                }
                true
            }
            Pointer::Scroll { dy, .. } => {
                let max = (self.content_height() - area.h).max(0);
                let s = (self.scroll + dy * 40).clamp(0, max);
                let changed = s != self.scroll;
                self.scroll = s;
                changed
            }
            Pointer::Leave => {
                let changed = self.hover_category.is_some();
                self.hover_category = None;
                changed
            }
        }
    }

    fn key(&mut self, ev: &KeyEvent, ctx: &mut Ctx) -> bool {
        if !ev.pressed {
            return false;
        }
        if let Some((_, field)) = &mut self.editing {
            return match ev.key {
                Key::Enter => {
                    self.finish_edit(ctx);
                    true
                }
                Key::Escape => {
                    self.editing = None;
                    true
                }
                _ => field.key(ev),
            };
        }
        let n = CATEGORIES.len();
        let next = match ev.key {
            Key::Up | Key::PageUp => (self.category + n - 1) % n,
            Key::Down | Key::PageDown | Key::Tab => (self.category + 1) % n,
            _ => return false,
        };
        self.category = next;
        self.scroll = 0;
        true
    }
}
