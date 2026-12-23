use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;

use vise::{Canvas, Color, Image, Paint, Rect};

use crate::icons::{Icon, draw_icon, icon_by_name};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub args: Vec<String>,
    pub icon: Icon,
    pub color: Color,
    pub image: Option<String>,
    pub pinned: bool,
}

impl App {
    pub fn new(id: &str, name: &str, exec: &str, icon: Icon, color: Color) -> App {
        App { id: id.into(), name: name.into(), exec: exec.into(), args: Vec::new(), icon, color, image: None, pinned: false }
    }

    pub fn parse(id: &str, text: &str) -> Option<App> {
        let mut app = App::new(id, id, "", Icon::Window, Color::hex(0x5B5F7A));
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "name" => app.name = rt::i18n::tr(value).into(),
                "exec" => app.exec = value.into(),
                "args" => app.args = value.split_whitespace().map(String::from).collect(),
                "icon" => app.icon = icon_by_name(value).unwrap_or(app.icon),
                "color" => {
                    if let Some(c) = value.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok()) {
                        app.color = Color::hex(c);
                    }
                }
                "image" => app.image = Some(value.into()),
                "pinned" => app.pinned = matches!(value, "true" | "yes" | "tak" | "1"),
                _ => {}
            }
        }
        (!app.exec.is_empty()).then_some(app)
    }
}

pub fn app_tile(c: &mut Canvas, rect: Rect, icon: Icon, color: Color) {
    let radius = rect.w * 23 / 100;
    c.fill_rounded(rect, radius, Paint::Vertical(color.lighten(40), color.darken(30)));
    c.stroke_rounded(rect, radius, 1, Color::rgba(255, 255, 255, 0x40));
    let s = rect.w * 56 / 100;
    draw_icon(c, icon, rect.centered(s, s), Color::WHITE);
}

struct CachedIcon {
    path: String,
    size: i32,
    image: Option<Box<Image>>,
    /// When a failed read may be tried again; 0 once the outcome is final.
    retry_at: u64,
}

struct IconCache(UnsafeCell<Vec<CachedIcon>>);

unsafe impl Sync for IconCache {}

static ICONS: IconCache = IconCache(UnsafeCell::new(Vec::new()));

/// A file that cannot be read yet (early in boot) is tried again after this.
const ICON_RETRY_MS: u64 = 2000;

/// Draws an SVG, or scales a bitmap (PNG, JPEG, QOI, BMP) to fit `size`.
fn render_icon(bytes: &[u8], size: i32) -> Option<Image> {
    if let Ok(img) = sys_wallpaper::decode::decode(bytes) {
        let scale = |v: i32| (v as i64 * size as i64 / img.width.max(img.height) as i64).max(1) as i32;
        return Some(sys_wallpaper::fit::resize(&img, scale(img.width), scale(img.height)));
    }
    core::str::from_utf8(bytes).ok().and_then(|t| vise::svg::render(t, size))
}

/// Renders an icon once per path and size; processes are single-threaded.
pub fn svg_icon(path: &str, size: i32) -> Option<&'static Image> {
    let cache = unsafe { &mut *ICONS.0.get() };
    let now = rt::time::now_ms();
    let at = cache.iter().position(|c| c.path == path && c.size == size);
    if let Some(i) = at.filter(|&i| cache[i].retry_at == 0 || now < cache[i].retry_at) {
        return cache[i].image.as_deref().map(|img| unsafe { &*(img as *const Image) });
    }
    let (image, retry_at) = match rt::fs::read(path) {
        Ok(bytes) => (render_icon(&bytes, size).map(Box::new), 0),
        Err(_) => (None, now + ICON_RETRY_MS),
    };
    let ptr = image.as_deref().map(|img| img as *const Image);
    let entry = CachedIcon { path: path.into(), size, image, retry_at };
    match at {
        Some(i) => cache[i] = entry,
        None => cache.push(entry),
    }
    ptr.map(|p| unsafe { &*p })
}

pub fn app_tile_of(c: &mut Canvas, rect: Rect, app: Option<&App>, fallback: Color) {
    let icon = app.and_then(|a| a.image.as_deref()).and_then(|path| svg_icon(path, rect.w * 80 / 100));
    match (icon, app) {
        (Some(img), _) => {
            let radius = rect.w * 23 / 100;
            c.fill_rounded(rect, radius, Paint::Vertical(Color::rgba(255, 255, 255, 0x30), Color::rgba(255, 255, 255, 0x10)));
            c.stroke_rounded(rect, radius, 1, Color::rgba(255, 255, 255, 0x40));
            c.blit(img, rect.x + (rect.w - img.width) / 2, rect.y + (rect.h - img.height) / 2);
        }
        (None, Some(a)) => app_tile(c, rect, a.icon, a.color),
        (None, None) => app_tile(c, rect, crate::icons::Icon::Window, fallback),
    }
}
