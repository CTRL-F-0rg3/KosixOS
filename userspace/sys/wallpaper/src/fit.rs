use vise::{Color, Image};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fit {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
    Tile,
}

impl Fit {
    pub const ALL: [Fit; 5] = [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Center, Fit::Tile];

    pub fn name(self) -> &'static str {
        match self {
            Fit::Fill => "fill",
            Fit::Fit => "fit",
            Fit::Stretch => "stretch",
            Fit::Center => "center",
            Fit::Tile => "tile",
        }
    }

    pub fn parse(s: &str) -> Option<Fit> {
        Some(match s {
            "fill" => Fit::Fill,
            "fit" => Fit::Fit,
            "stretch" => Fit::Stretch,
            "center" => Fit::Center,
            "tile" => Fit::Tile,
            _ => return None,
        })
    }
}

fn shrink(img: &Image, w: i32, h: i32) -> Image {
    let mut cur = img.clone();
    while cur.width >= w * 2 && cur.height >= h * 2 {
        cur = cur.downscale2();
    }
    cur
}

pub fn resize(img: &Image, w: i32, h: i32) -> Image {
    if img.width == w && img.height == h {
        return img.clone();
    }
    let src = shrink(img, w, h);
    let mut out = Image::new(w, h, 0);
    let sx = ((src.width as i64) << 16) / w.max(1) as i64;
    let sy = ((src.height as i64) << 16) / h.max(1) as i64;
    for y in 0..h {
        let fy = ((y as i64 * sy + sy / 2 - 32768).max(0)).min(((src.height - 1) as i64) << 16);
        let (y0, ty) = ((fy >> 16) as i32, (fy & 0xFFFF) as u32 >> 8);
        let y1 = (y0 + 1).min(src.height - 1);
        for x in 0..w {
            let fx = ((x as i64 * sx + sx / 2 - 32768).max(0)).min(((src.width - 1) as i64) << 16);
            let (x0, tx) = ((fx >> 16) as i32, (fx & 0xFFFF) as u32 >> 8);
            let x1 = (x0 + 1).min(src.width - 1);
            let top = mix(src.at(x0, y0), src.at(x1, y0), tx);
            let bottom = mix(src.at(x0, y1), src.at(x1, y1), tx);
            out.pixels[(y * w + x) as usize] = mix(top, bottom, ty);
        }
    }
    out
}

fn mix(a: u32, b: u32, t: u32) -> u32 {
    let ch = |s: u32| ((((a >> s) & 0xFF) * (256 - t) + ((b >> s) & 0xFF) * t) >> 8) << s;
    ch(24) | ch(16) | ch(8) | ch(0)
}

pub fn crop(img: &Image, x: i32, y: i32, w: i32, h: i32) -> Image {
    let mut out = Image::new(w, h, 0);
    for row in 0..h {
        let src = ((y + row) * img.width + x) as usize;
        out.pixels[(row * w) as usize..((row + 1) * w) as usize].copy_from_slice(&img.pixels[src..src + w as usize]);
    }
    out
}

fn place(dst: &mut Image, src: &Image, x: i32, y: i32) {
    for row in 0..src.height {
        let ty = y + row;
        if ty < 0 || ty >= dst.height {
            continue;
        }
        for col in 0..src.width {
            let tx = x + col;
            if tx >= 0 && tx < dst.width {
                dst.pixels[(ty * dst.width + tx) as usize] = src.at(col, row);
            }
        }
    }
}

pub fn fit(img: &Image, w: i32, h: i32, mode: Fit, background: Color) -> Image {
    let (iw, ih) = (img.width.max(1) as i64, img.height.max(1) as i64);
    let mut out = Image::new(w, h, background.0 | 0xFF00_0000);
    match mode {
        Fit::Stretch => return resize(img, w, h),
        Fit::Fill => {
            let cover = (w as i64 * ih).max(h as i64 * iw);
            let (sw, sh) = ((cover / ih) as i32, (cover / iw) as i32);
            let scaled = resize(img, sw.max(w), sh.max(h));
            return crop(&scaled, (scaled.width - w) / 2, (scaled.height - h) / 2, w, h);
        }
        Fit::Fit => {
            let contain = (w as i64 * ih).min(h as i64 * iw);
            let (sw, sh) = (((contain / ih) as i32).max(1), ((contain / iw) as i32).max(1));
            let scaled = resize(img, sw, sh);
            place(&mut out, &scaled, (w - sw) / 2, (h - sh) / 2);
        }
        Fit::Center => place(&mut out, img, (w - img.width) / 2, (h - img.height) / 2),
        Fit::Tile => {
            for y in (0..h).step_by(img.height.max(1) as usize) {
                for x in (0..w).step_by(img.width.max(1) as usize) {
                    place(&mut out, img, x, y);
                }
            }
        }
    }
    out
}
