//! The system theme (`theme.conf`: colours, accent, radii, glass) and the
//! window rules (`windows.conf`) shared by the desktop and applications.

#![no_std]

extern crate alloc;

pub mod windows;

use alloc::string::String;

use vise::Color;
use wire::Decor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub background: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub glass: Color,
    pub border: Color,
    pub hover: Color,
    pub pressed: Color,
    pub text: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub warning: Color,
    pub success: Color,
    pub shadow: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub radius: i32,
    pub radius_small: i32,
    pub spacing: i32,
    pub padding: i32,
    pub control_height: i32,
    pub font: u16,
    pub font_small: u16,
    pub font_title: u16,
    pub blur: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    pub palette: Palette,
    pub metrics: Metrics,
    pub animations: bool,
    pub shadows: bool,
    pub buttons_right: bool,
    /// Alpha of application backgrounds; below 255 the frosted window body shows through.
    pub app_alpha: u8,
}

pub const CONFIG_NAME: &str = "theme.conf";

const METRICS: Metrics = Metrics {
    radius: 14,
    radius_small: 8,
    spacing: 8,
    padding: 12,
    control_height: 32,
    font: 14,
    font_small: 12,
    font_title: 18,
    blur: 26,
};

const ACCENT: Color = Color::hex(0x8B5CF6);

impl Theme {
    pub fn dark() -> Theme {
        Theme {
            name: String::from("ciemny"),
            dark: true,
            palette: Palette {
                background: Color::hex(0x100C1C),
                surface: Color::hex(0x2A2240),
                surface_alt: Color::hex(0x221B36),
                glass: Color::rgba(0x1E, 0x18, 0x30, 0xC8),
                border: Color::rgba(0xFF, 0xFF, 0xFF, 0x40),
                hover: Color::rgba(0xFF, 0xFF, 0xFF, 0x1C),
                pressed: Color::rgba(0xFF, 0xFF, 0xFF, 0x30),
                text: Color::hex(0xF0ECFA),
                text_dim: Color::hex(0xA8A0C0),
                accent: ACCENT,
                on_accent: Color::WHITE,
                danger: Color::hex(0xFF5F57),
                warning: Color::hex(0xFEBC2E),
                success: Color::hex(0x28C840),
                shadow: Color::rgba(0, 0, 0, 0x90),
            },
            metrics: METRICS,
            animations: true,
            shadows: true,
            buttons_right: false,
            app_alpha: 255,
        }
    }

    pub fn light() -> Theme {
        Theme {
            name: String::from("jasny"),
            dark: false,
            palette: Palette {
                background: Color::hex(0xE9E6F2),
                surface: Color::hex(0xFFFFFF),
                surface_alt: Color::hex(0xF3F1F8),
                glass: Color::rgba(0xFA, 0xF8, 0xFF, 0xC8),
                border: Color::rgba(0x20, 0x10, 0x40, 0x30),
                hover: Color::rgba(0x20, 0x10, 0x40, 0x14),
                pressed: Color::rgba(0x20, 0x10, 0x40, 0x26),
                text: Color::hex(0x1E1830),
                text_dim: Color::hex(0x6A6480),
                accent: ACCENT,
                on_accent: Color::WHITE,
                danger: Color::hex(0xE5484D),
                warning: Color::hex(0xD99A00),
                success: Color::hex(0x1F9D3A),
                shadow: Color::rgba(0x20, 0x10, 0x40, 0x50),
            },
            metrics: METRICS,
            animations: true,
            shadows: true,
            buttons_right: false,
            app_alpha: 255,
        }
    }

    pub fn with_accent(mut self, accent: Color) -> Theme {
        self.palette.accent = accent;
        self.palette.on_accent = if accent.luma() > 160 { Color::hex(0x1E1830) } else { Color::WHITE };
        self
    }

    pub fn decor(&self) -> Decor {
        let p = &self.palette;
        let flags = if self.shadows { wire::DECOR_SHADOWS } else { 0 }
            | if self.animations { wire::DECOR_ANIMATIONS } else { 0 }
            | if self.buttons_right { wire::DECOR_BUTTONS_RIGHT } else { 0 };
        Decor {
            glass: p.glass.0,
            surface: p.surface.0,
            border: p.border.0,
            text: p.text.0,
            text_dim: p.text_dim.0,
            shadow: p.shadow.with_alpha(0xFF).0,
            close: p.danger.0,
            minimize: p.warning.0,
            maximize: p.success.0,
            accent: p.accent.0,
            idle: p.hover.0,
            radius: self.metrics.radius.clamp(0, 255) as u8,
            blur: self.metrics.blur,
            flags,
        }
    }

    pub fn parse(text: &str) -> Theme {
        let mut theme = Theme::dark();
        for (key, value) in pairs(text) {
            if key == "mode" {
                let accent = theme.palette.accent;
                theme = if value == "light" || value == "jasny" { Theme::light() } else { Theme::dark() }.with_accent(accent);
            }
        }
        for (key, value) in pairs(text) {
            let m = &mut theme.metrics;
            match key {
                "accent" => {
                    if let Some(c) = parse_color(value) {
                        theme = theme.with_accent(c);
                    }
                }
                "radius" => m.radius = value.parse().unwrap_or(m.radius),
                "blur" => m.blur = value.parse().unwrap_or(m.blur),
                "font" => m.font = value.parse().unwrap_or(m.font),
                "animations" => theme.animations = parse_bool(value, theme.animations),
                "shadows" => theme.shadows = parse_bool(value, theme.shadows),
                "buttons" => theme.buttons_right = value == "right",
                "glass" => {
                    if let Some(a) = percent(value) {
                        theme.palette.glass = theme.palette.glass.with_alpha(a);
                    }
                }
                "app_background" => theme.app_alpha = percent(value).unwrap_or(theme.app_alpha),
                _ => {}
            }
        }
        theme.apply_app_alpha();
        theme
    }

    /// Translucent applications get translucent panels too, so the
    /// frosted desktop shows through evenly.
    fn apply_app_alpha(&mut self) {
        let a = self.app_alpha;
        let p = &mut self.palette;
        for color in [&mut p.background, &mut p.surface, &mut p.surface_alt] {
            *color = color.with_alpha(color.a().min(a));
        }
    }

    pub fn load(path: &str) -> Theme {
        rt::fs::read_to_string(path).map_or_else(|_| Theme::dark(), |t| Theme::parse(&t))
    }

    /// The user's theme, falling back to the system one in /etc/sys.
    pub fn load_personal() -> Theme {
        rt::config::read(CONFIG_NAME).map_or_else(Theme::dark, |t| Theme::parse(&t))
    }
}

pub fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().map(str::trim).filter(|l| !l.starts_with('#')).filter_map(|line| {
        let (k, v) = line.split_once('=')?;
        let (k, v) = (k.trim(), v.trim());
        (!k.is_empty()).then_some((k, v))
    })
}

pub fn parse_color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(Color::hex(v)),
        8 => Some(Color((v & 0xFF) << 24 | v >> 8)),
        _ => None,
    }
}

/// Parses `0..=100` (an optional `%` is allowed) into an alpha value.
pub fn percent(s: &str) -> Option<u8> {
    let p: u32 = s.trim().trim_end_matches('%').parse().ok()?;
    Some((p.min(100) * 255 / 100) as u8)
}

pub fn parse_bool(s: &str, default: bool) -> bool {
    match s {
        "true" | "yes" | "on" | "1" | "tak" => true,
        "false" | "no" | "off" | "0" | "nie" => false,
        _ => default,
    }
}
