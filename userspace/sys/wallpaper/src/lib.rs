//! Wallpapers: decoding PNG, JPEG, QOI, BMP and PPM, fitting images to the
//! screen and generated wallpapers.

#![no_std]

extern crate alloc;

pub mod decode;
pub mod fit;
pub mod generate;
pub mod nebula;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use vise::{Color, Image};

pub use decode::{Error, decode};
pub use fit::Fit;
pub use generate::Night;

const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "qoi", "bmp", "ppm"];

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Solid(Color),
    Linear { from: Color, to: Color, angle: f32 },
    Radial { inner: Color, outer: Color },
    Mesh([Color; 4]),
    Night { colors: Night, seed: u32 },
    Nebula(u32),
    File(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wallpaper {
    pub source: Source,
    pub fit: Fit,
    pub background: Color,
    pub dim: u8,
    pub blur: i32,
}

impl Default for Wallpaper {
    fn default() -> Self {
        Wallpaper { source: Source::Night { colors: Night::default(), seed: 7 }, fit: Fit::Fill, background: Color::hex(0x100C1C), dim: 0, blur: 0 }
    }
}

pub const CONFIG_NAME: &str = "wallpaper.conf";

/// The config file in effect and its modification time.
pub fn active_config() -> Option<(String, u64)> {
    rt::config::active(CONFIG_NAME)
}

pub fn load_config() -> Option<Wallpaper> {
    rt::config::read(CONFIG_NAME).map(|t| Wallpaper::parse(&t))
}

pub fn save_user_config(wp: &Wallpaper) -> rt::fs::Result<()> {
    rt::config::write_user(CONFIG_NAME, wp.text().as_bytes())
}

pub fn load(path: &str) -> Result<Image, Error> {
    let data = rt::fs::read(path).map_err(|_| Error::Io)?;
    decode(&data)
}

pub fn is_image(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| IMAGE_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub fn scan(dir: &str) -> Vec<String> {
    let mut found: Vec<String> = rt::fs::read_dir(dir)
        .map(|entries| entries.into_iter().filter(|e| !e.is_dir && is_image(&e.name)).map(|e| alloc::format!("{}/{}", dir.trim_end_matches('/'), e.name)).collect())
        .unwrap_or_default();
    found.sort();
    found
}

fn color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6).map(Color::hex)
}

fn colors<const N: usize>(s: &str) -> Option<[Color; N]> {
    let list: Vec<Color> = s.split_whitespace().filter_map(color).collect();
    list.try_into().ok()
}

impl Wallpaper {
    pub fn parse(text: &str) -> Wallpaper {
        let mut wp = Wallpaper::default();
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "source" => {
                    if let Some(s) = Source::parse(value) {
                        wp.source = s;
                    }
                }
                "fit" => wp.fit = Fit::parse(value).unwrap_or(wp.fit),
                "background" => wp.background = color(value).unwrap_or(wp.background),
                "dim" => wp.dim = value.parse().unwrap_or(wp.dim),
                "blur" => wp.blur = value.parse().unwrap_or(wp.blur),
                _ => {}
            }
        }
        wp
    }

    pub fn text(&self) -> String {
        let bg = self.background;
        alloc::format!(
            "source = {}\nfit = {}\nbackground = #{:02x}{:02x}{:02x}\ndim = {}\nblur = {}\n",
            self.source.spec(),
            self.fit.name(),
            bg.r(),
            bg.g(),
            bg.b(),
            self.dim,
            self.blur
        )
    }

    pub fn render(&self, w: i32, h: i32) -> Result<Image, Error> {
        let mut img = match &self.source {
            Source::Solid(c) => generate::solid(w, h, *c),
            Source::Linear { from, to, angle } => generate::linear(w, h, *from, *to, *angle),
            Source::Radial { inner, outer } => generate::radial(w, h, *inner, *outer, 0.5, 0.35),
            Source::Mesh(c) => generate::mesh(w, h, *c),
            Source::Night { colors, seed } => generate::night(w, h, colors, *seed),
            Source::Nebula(seed) => nebula::nebula(w, h, *seed),
            Source::File(path) => fit::fit(&load(path)?, w, h, self.fit, self.background),
        };
        if self.blur > 0 {
            vise::blur::box_blur(&mut img, self.blur, 3);
        }
        if self.dim > 0 {
            darken(&mut img, self.dim);
        }
        Ok(img)
    }

    pub fn render_or_default(&self, w: i32, h: i32) -> Image {
        self.render(w, h).unwrap_or_else(|_| Wallpaper::default().render(w, h).unwrap_or_else(|_| generate::solid(w, h, self.background)))
    }
}

fn hex(c: Color) -> String {
    alloc::format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

impl Source {
    pub fn spec(&self) -> String {
        match self {
            Source::Solid(c) => alloc::format!("solid: {}", hex(*c)),
            Source::Linear { from, to, angle } => alloc::format!("linear: {} {} {}", hex(*from), hex(*to), *angle as i32),
            Source::Radial { inner, outer } => alloc::format!("radial: {} {}", hex(*inner), hex(*outer)),
            Source::Mesh(c) => alloc::format!("mesh: {} {} {} {}", hex(c[0]), hex(c[1]), hex(c[2]), hex(c[3])),
            Source::Night { seed, .. } => alloc::format!("night: {seed}"),
            Source::Nebula(seed) => alloc::format!("nebula: {seed}"),
            Source::File(path) => alloc::format!("file: {path}"),
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        let (kind, rest) = s.split_once(':').unwrap_or((s, ""));
        let rest = rest.trim();
        Some(match kind.trim() {
            "solid" => Source::Solid(color(rest)?),
            "linear" => {
                let mut parts = rest.split_whitespace();
                let (from, to) = (color(parts.next()?)?, color(parts.next()?)?);
                Source::Linear { from, to, angle: parts.next().and_then(|a| a.parse().ok()).unwrap_or(180.0) }
            }
            "radial" => {
                let [inner, outer] = colors(rest)?;
                Source::Radial { inner, outer }
            }
            "mesh" => Source::Mesh(colors(rest)?),
            "night" => Source::Night { colors: Night::default(), seed: rest.parse().unwrap_or(7) },
            "nebula" => Source::Nebula(rest.parse().unwrap_or(7)),
            "file" => Source::File(rest.to_string()),
            _ => return None,
        })
    }
}

pub fn darken(img: &mut Image, amount: u8) {
    let keep = 255 - amount as u32;
    for p in img.pixels.iter_mut() {
        let ch = |s: u32| (((*p >> s) & 0xFF) * keep / 255) << s;
        *p = (*p & 0xFF00_0000) | ch(16) | ch(8) | ch(0);
    }
}

pub fn crossfade(from: &Image, to: &Image, t: u8) -> Image {
    let t = t as u32;
    let pixels = from
        .pixels
        .iter()
        .zip(to.pixels.iter())
        .map(|(&a, &b)| {
            let ch = |s: u32| ((((a >> s) & 0xFF) * (255 - t) + ((b >> s) & 0xFF) * t) / 255) << s;
            0xFF00_0000 | ch(16) | ch(8) | ch(0)
        })
        .collect();
    Image { width: to.width, height: to.height, pixels }
}

pub struct Slideshow {
    pub paths: Vec<String>,
    pub interval_ms: u64,
    index: usize,
    next_at: u64,
}

impl Slideshow {
    pub fn new(paths: Vec<String>, interval_ms: u64, now: u64) -> Slideshow {
        Slideshow { paths, interval_ms: interval_ms.max(1000), index: 0, next_at: now + interval_ms }
    }

    pub fn from_dir(dir: &str, interval_ms: u64, now: u64) -> Slideshow {
        Slideshow::new(scan(dir), interval_ms, now)
    }

    pub fn current(&self) -> Option<&str> {
        self.paths.get(self.index).map(String::as_str)
    }

    pub fn tick(&mut self, now: u64) -> Option<&str> {
        if self.paths.len() < 2 || now < self.next_at {
            return None;
        }
        self.next_at = now + self.interval_ms;
        self.index = (self.index + 1) % self.paths.len();
        self.current()
    }

    pub fn deadline(&self) -> u64 {
        self.next_at
    }
}
