use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use vise::global::Global;
use vise::{Canvas, Color, Mask, Path, Rect};

const GRID: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Icon {
    Terminal,
    Folder,
    Settings,
    Power,
    Apps,
    Search,
    Close,
    Minimize,
    Maximize,
    Plus,
    Wifi,
    Volume,
    Battery,
    Clock,
    Home,
    Image,
    Music,
    Code,
    Info,
    Check,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Bell,
    Lock,
    Globe,
    Text,
    Monitor,
    Window,
    Trash,
    Game,
    Play,
    Pause,
    Previous,
    Next,
    Bluetooth,
    Usb,
    File,
    VolumeMute,
    VolumeLow,
    Ethernet,
    Refresh,
    Calculator,
}

pub const ALL: [Icon; 44] = [
    Icon::Terminal,
    Icon::Folder,
    Icon::Settings,
    Icon::Power,
    Icon::Apps,
    Icon::Search,
    Icon::Close,
    Icon::Minimize,
    Icon::Maximize,
    Icon::Plus,
    Icon::Wifi,
    Icon::Volume,
    Icon::Battery,
    Icon::Clock,
    Icon::Home,
    Icon::Image,
    Icon::Music,
    Icon::Code,
    Icon::Info,
    Icon::Check,
    Icon::ChevronLeft,
    Icon::ChevronRight,
    Icon::ChevronUp,
    Icon::ChevronDown,
    Icon::Bell,
    Icon::Lock,
    Icon::Globe,
    Icon::Text,
    Icon::Monitor,
    Icon::Window,
    Icon::Trash,
    Icon::Game,
    Icon::Play,
    Icon::Pause,
    Icon::Previous,
    Icon::Next,
    Icon::Bluetooth,
    Icon::Usb,
    Icon::File,
    Icon::VolumeMute,
    Icon::VolumeLow,
    Icon::Ethernet,
    Icon::Refresh,
    Icon::Calculator,
];

const NAMES: [&str; 44] = [
    "terminal", "folder", "settings", "power", "apps", "search", "close", "minimize", "maximize", "plus", "wifi", "volume", "battery", "clock",
    "home", "image", "music", "code", "info", "check", "chevron-left", "chevron-right", "chevron-up", "chevron-down", "bell", "lock", "globe",
    "text", "monitor", "window", "trash", "game", "play", "pause", "previous", "next", "bluetooth", "usb",
    "file", "volume-mute", "volume-low", "ethernet", "refresh", "calculator",
];

impl Icon {
    pub fn name(self) -> &'static str {
        NAMES[ALL.iter().position(|&i| i == self).unwrap_or(0)]
    }
}

pub fn icon_by_name(name: &str) -> Option<Icon> {
    NAMES.iter().position(|&n| n == name).map(|i| ALL[i])
}

fn point(cx: f32, cy: f32, r: f32, deg: f32) -> (f32, f32) {
    let a = deg.to_radians();
    (cx + r * libm::cosf(a), cy - r * libm::sinf(a))
}

fn arc(cx: f32, cy: f32, r: f32, width: f32, from: f32, to: f32) -> Path {
    let steps = 24;
    let outer = r + width / 2.0;
    let inner = r - width / 2.0;
    let mut pts: Vec<(f32, f32)> = (0..=steps).map(|i| point(cx, cy, outer, from + (to - from) * i as f32 / steps as f32)).collect();
    pts.extend((0..=steps).rev().map(|i| point(cx, cy, inner, from + (to - from) * i as f32 / steps as f32)));
    Path::polygon(&pts)
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, reverse: bool) -> Path {
    let steps = 32;
    let pts: Vec<(f32, f32)> = (0..steps)
        .map(|i| {
            let k = if reverse { steps - i } else { i };
            let a = (k as f32 / steps as f32) * core::f32::consts::TAU;
            (cx + rx * libm::cosf(a), cy + ry * libm::sinf(a))
        })
        .collect();
    Path::polygon(&pts)
}

fn ellipse_ring(cx: f32, cy: f32, rx: f32, ry: f32, w: f32) -> Path {
    ellipse(cx, cy, rx + w / 2.0, ry + w / 2.0, false).append(ellipse(cx, cy, rx - w / 2.0, ry - w / 2.0, true))
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Path {
    Path::polygon(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}

fn rect_rev(x: f32, y: f32, w: f32, h: f32) -> Path {
    Path::polygon(&[(x, y), (x, y + h), (x + w, y + h), (x + w, y)])
}

fn frame(x: f32, y: f32, w: f32, h: f32, t: f32) -> Path {
    rect(x, y, w, h).append(rect_rev(x + t, y + t, w - 2.0 * t, h - 2.0 * t))
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32, w: f32) -> Path {
    Path::stroke_line(x0, y0, x1, y1, w)
}

fn polyline(points: &[(f32, f32)], w: f32) -> Path {
    points.windows(2).fold(Path::new(), |p, s| p.append(line(s[0].0, s[0].1, s[1].0, s[1].1, w)))
}

fn gear() -> Path {
    let mut p = Path::circle(12.0, 12.0, 7.0);
    for i in 0..8 {
        let deg = i as f32 * 45.0;
        let (a, b) = (point(12.0, 12.0, 6.0, deg - 11.0), point(12.0, 12.0, 6.0, deg + 11.0));
        let (c, d) = (point(12.0, 12.0, 10.5, deg + 8.0), point(12.0, 12.0, 10.5, deg - 8.0));
        p = p.append(Path::polygon(&[a, d, c, b]));
    }
    p.append(Path::circle_rev(12.0, 12.0, 3.0))
}

pub fn path(icon: Icon) -> Path {
    const W: f32 = 2.0;
    match icon {
        Icon::Terminal => frame(2.0, 4.0, 20.0, 16.0, W)
            .append(polyline(&[(6.5, 9.0), (9.5, 12.0), (6.5, 15.0)], W))
            .append(line(11.5, 15.5, 17.0, 15.5, W)),
        Icon::Folder => Path::polygon(&[(2.0, 5.0), (9.0, 5.0), (11.0, 7.5), (22.0, 7.5), (22.0, 19.5), (2.0, 19.5)]),
        Icon::Settings => gear(),
        Icon::Power => arc(12.0, 13.0, 7.5, W, 125.0, 415.0).append(line(12.0, 2.5, 12.0, 11.0, W)),
        Icon::Apps => (0..APP_DOTS.len()).fold(Path::new(), |p, i| p.append(app_dot(i))),
        Icon::Search => Path::ring(10.0, 10.0, 6.5, W).append(line(15.0, 15.0, 20.5, 20.5, 2.5)),
        Icon::Close => line(6.0, 6.0, 18.0, 18.0, W).append(line(18.0, 6.0, 6.0, 18.0, W)),
        Icon::Minimize => line(6.0, 12.0, 18.0, 12.0, W),
        Icon::Maximize => frame(5.0, 5.0, 14.0, 14.0, W),
        Icon::Plus => line(12.0, 5.0, 12.0, 19.0, W).append(line(5.0, 12.0, 19.0, 12.0, W)),
        Icon::Wifi => arc(12.0, 19.0, 15.0, W, 50.0, 130.0)
            .append(arc(12.0, 19.0, 10.0, W, 50.0, 130.0))
            .append(arc(12.0, 19.0, 5.0, W, 50.0, 130.0))
            .append(Path::circle(12.0, 19.0, 1.6)),
        Icon::Volume => speaker()
            .append(arc(12.0, 12.0, 4.5, W, -50.0, 50.0))
            .append(arc(12.0, 12.0, 8.5, W, -50.0, 50.0)),
        Icon::Battery => frame(2.0, 7.0, 18.0, 10.0, W).append(rect(20.0, 10.0, 2.0, 4.0)).append(rect(5.0, 10.0, 9.0, 4.0)),
        Icon::Clock => Path::ring(12.0, 12.0, 9.0, W).append(polyline(&[(12.0, 6.5), (12.0, 12.0), (16.0, 14.0)], W)),
        Icon::Home => Path::polygon(&[(12.0, 3.0), (22.0, 12.0), (19.0, 12.0), (19.0, 21.0), (14.5, 21.0), (14.5, 15.0), (9.5, 15.0), (9.5, 21.0), (5.0, 21.0), (5.0, 12.0), (2.0, 12.0)]),
        Icon::Image => frame(2.0, 4.0, 20.0, 16.0, W)
            .append(Path::polygon(&[(4.0, 18.0), (9.5, 11.0), (13.0, 15.0), (15.5, 12.5), (20.0, 18.0)]))
            .append(Path::circle(16.0, 8.5, 1.8)),
        Icon::Music => Path::circle(7.0, 18.0, 3.0)
            .append(Path::circle(17.0, 16.0, 3.0))
            .append(rect(8.5, 5.0, 2.0, 13.0))
            .append(rect(18.5, 3.0, 2.0, 13.0))
            .append(Path::polygon(&[(8.5, 5.0), (20.5, 3.0), (20.5, 6.5), (8.5, 8.5)])),
        Icon::Code => polyline(&[(8.0, 6.0), (2.5, 12.0), (8.0, 18.0)], W)
            .append(polyline(&[(16.0, 6.0), (21.5, 12.0), (16.0, 18.0)], W))
            .append(line(13.5, 4.0, 10.5, 20.0, W)),
        Icon::Info => Path::ring(12.0, 12.0, 9.0, W).append(Path::circle(12.0, 7.8, 1.4)).append(line(12.0, 10.5, 12.0, 17.0, W)),
        Icon::Check => polyline(&[(4.5, 12.5), (9.5, 17.5), (19.5, 6.5)], 2.5),
        Icon::ChevronLeft => polyline(&[(15.0, 5.0), (8.0, 12.0), (15.0, 19.0)], W),
        Icon::ChevronRight => polyline(&[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)], W),
        Icon::ChevronUp => polyline(&[(5.0, 15.0), (12.0, 8.0), (19.0, 15.0)], W),
        Icon::ChevronDown => polyline(&[(5.0, 9.0), (12.0, 16.0), (19.0, 9.0)], W),
        Icon::Bell => Path::new()
            .move_to(12.0, 3.0)
            .cubic_to(16.5, 3.0, 18.0, 6.5, 18.0, 10.0)
            .line_to(18.0, 15.0)
            .line_to(20.5, 18.0)
            .line_to(3.5, 18.0)
            .line_to(6.0, 15.0)
            .line_to(6.0, 10.0)
            .cubic_to(6.0, 6.5, 7.5, 3.0, 12.0, 3.0)
            .close()
            .append(Path::circle(12.0, 20.5, 2.0)),
        Icon::Lock => rect(4.0, 10.0, 16.0, 11.0).append(arc(12.0, 10.0, 5.0, W, 0.0, 180.0)),
        Icon::Globe => Path::ring(12.0, 12.0, 9.0, W)
            .append(ellipse_ring(12.0, 12.0, 4.0, 9.0, 1.6))
            .append(line(3.5, 12.0, 20.5, 12.0, 1.6)),
        Icon::Text => frame(4.0, 2.0, 16.0, 20.0, W)
            .append(line(8.0, 8.0, 16.0, 8.0, 1.6))
            .append(line(8.0, 12.0, 16.0, 12.0, 1.6))
            .append(line(8.0, 16.0, 13.0, 16.0, 1.6)),
        Icon::Monitor => frame(2.0, 3.0, 20.0, 14.0, W).append(rect(11.0, 17.0, 2.0, 3.0)).append(rect(7.0, 19.5, 10.0, 2.0)),
        Icon::Window => frame(2.0, 4.0, 20.0, 16.0, W).append(rect(2.0, 4.0, 20.0, 5.0)),
        Icon::Calculator => frame(4.0, 2.0, 16.0, 20.0, W)
            .append(rect(7.0, 5.0, 10.0, 3.5))
            .append(rect(7.0, 11.0, 2.4, 2.2))
            .append(rect(11.0, 11.0, 2.4, 2.2))
            .append(rect(15.0, 11.0, 2.4, 2.2))
            .append(rect(7.0, 14.3, 2.4, 2.2))
            .append(rect(11.0, 14.3, 2.4, 2.2))
            .append(rect(15.0, 14.3, 2.4, 2.2))
            .append(rect(7.0, 17.6, 2.4, 2.2))
            .append(rect(11.0, 17.6, 2.4, 2.2))
            .append(rect(15.0, 17.6, 2.4, 2.2)),
        Icon::Trash => rect(3.5, 5.0, 17.0, 2.0)
            .append(rect(9.0, 2.5, 6.0, 2.5))
            .append(Path::polygon(&[(5.5, 8.5), (18.5, 8.5), (17.0, 21.5), (7.0, 21.5)]))
            .append(rect_rev(9.0, 11.0, 1.6, 8.0))
            .append(rect_rev(13.4, 11.0, 1.6, 8.0)),
        Icon::Game => Path::new()
            .move_to(7.0, 6.0)
            .line_to(17.0, 6.0)
            .cubic_to(21.0, 6.0, 23.0, 17.0, 20.5, 18.5)
            .cubic_to(18.5, 19.5, 16.5, 15.5, 15.0, 15.5)
            .line_to(9.0, 15.5)
            .cubic_to(7.5, 15.5, 5.5, 19.5, 3.5, 18.5)
            .cubic_to(1.0, 17.0, 3.0, 6.0, 7.0, 6.0)
            .close()
            .append(rect_rev(6.0, 9.6, 5.0, 1.8))
            .append(rect_rev(7.6, 8.0, 1.8, 5.0))
            .append(Path::circle_rev(16.5, 9.5, 1.3))
            .append(Path::circle_rev(16.5, 12.5, 1.3)),
        Icon::Play => Path::polygon(&[(7.0, 4.0), (20.0, 12.0), (7.0, 20.0)]),
        Icon::Pause => rect(6.0, 4.0, 4.0, 16.0).append(rect(14.0, 4.0, 4.0, 16.0)),
        Icon::Previous => rect(5.0, 5.0, 2.5, 14.0).append(Path::polygon(&[(19.0, 5.0), (19.0, 19.0), (8.5, 12.0)])),
        Icon::Next => rect(16.5, 5.0, 2.5, 14.0).append(Path::polygon(&[(5.0, 5.0), (15.5, 12.0), (5.0, 19.0)])),
        Icon::Bluetooth => polyline(&[(7.0, 7.5), (17.0, 16.5), (12.0, 21.0), (12.0, 3.0), (17.0, 7.5), (7.0, 16.5)], W),
        Icon::Usb => line(12.0, 5.0, 12.0, 18.0, W)
            .append(Path::polygon(&[(9.0, 6.5), (12.0, 2.0), (15.0, 6.5)]))
            .append(Path::circle(12.0, 19.5, 2.5))
            .append(polyline(&[(12.0, 15.0), (7.0, 12.0), (7.0, 9.5)], W))
            .append(rect(5.5, 6.5, 3.0, 3.0))
            .append(polyline(&[(12.0, 13.0), (17.0, 10.0), (17.0, 8.5)], W))
            .append(Path::circle(17.0, 7.0, 1.8)),
        Icon::File => Path::polygon(&[(5.0, 2.0), (14.0, 2.0), (19.0, 7.0), (19.0, 22.0), (5.0, 22.0)])
            .append(Path::polygon(&[(7.0, 4.0), (7.0, 20.0), (17.0, 20.0), (17.0, 9.0), (12.0, 9.0), (12.0, 4.0)])),
        Icon::VolumeMute => speaker().append(line(15.0, 9.0, 21.0, 15.0, W)).append(line(21.0, 9.0, 15.0, 15.0, W)),
        Icon::VolumeLow => speaker().append(arc(12.0, 12.0, 4.5, W, -50.0, 50.0)),
        Icon::Refresh => {
            let arc: Vec<(f32, f32)> = (0..=14).map(|i| point(12.0, 12.0, 7.5, 70.0 + i as f32 * 20.0)).collect();
            let (x, y) = point(12.0, 12.0, 7.5, 70.0);
            polyline(&arc, W).append(Path::polygon(&[(x - 4.5, y - 2.5), (x + 2.5, y - 4.5), (x + 0.5, y + 2.5)]))
        }
        Icon::Ethernet => rect(9.0, 2.0, 6.0, 5.0)
            .append(rect(11.0, 7.0, 2.0, 4.0))
            .append(rect(4.0, 11.0, 16.0, 2.0))
            .append(rect(4.0, 13.0, 2.0, 4.0))
            .append(rect(18.0, 13.0, 2.0, 4.0))
            .append(rect(2.0, 17.0, 6.0, 5.0))
            .append(rect(16.0, 17.0, 6.0, 5.0)),
    }
}

fn speaker() -> Path {
    Path::polygon(&[(3.0, 9.0), (7.0, 9.0), (12.0, 4.5), (12.0, 19.5), (7.0, 15.0), (3.0, 15.0)])
}

static MASKS: Global<BTreeMap<(Icon, i32), Mask>> = Global::new();

pub fn mask(icon: Icon, size: i32) -> &'static Mask {
    let size = size.max(4);
    MASKS.get_or_init(BTreeMap::new).entry((icon, size)).or_insert_with(|| path(icon).rasterize(size, size, size as f32 / GRID))
}

/// The launcher icon is a 3×3 grid of dots in the KosixOS spectrum, so it
/// reads as "all apps" without resembling any other system's logo.
const APP_DOTS: [u32; 9] = [0x8B5CF6, 0x6366F1, 0x3B82F6, 0xD946EF, 0xA78BFA, 0x06B6D4, 0xF43F5E, 0xF59E0B, 0x10B981];

fn app_dot(i: usize) -> Path {
    let (col, row) = ((i % 3) as f32, (i / 3) as f32);
    Path::circle(5.0 + col * 7.0, 5.0 + row * 7.0, 2.9)
}

static DOT_MASKS: Global<BTreeMap<(usize, i32), Mask>> = Global::new();

fn draw_app_dots(c: &mut Canvas, x: i32, y: i32, size: i32, tint: Color) {
    for (i, &hex) in APP_DOTS.iter().enumerate() {
        let m = DOT_MASKS.get_or_init(BTreeMap::new).entry((i, size)).or_insert_with(|| app_dot(i).rasterize(size, size, size as f32 / GRID));
        c.draw_mask(m, x, y, Color::hex(hex).with_alpha(tint.a()));
    }
}

pub fn draw_icon(c: &mut Canvas, icon: Icon, area: Rect, color: Color) {
    let size = area.w.min(area.h).max(4);
    let (x, y) = (area.x + (area.w - size) / 2, area.y + (area.h - size) / 2);
    if icon == Icon::Apps {
        draw_app_dots(c, x, y, size, color);
        return;
    }
    c.draw_mask(mask(icon, size), x, y, color);
}
