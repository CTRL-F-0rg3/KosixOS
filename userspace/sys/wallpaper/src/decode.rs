use alloc::vec;
use alloc::vec::Vec;

use vise::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Io,
    Format,
    Unsupported,
    Corrupt,
    TooLarge,
}

const MAX_PIXELS: usize = 8192 * 8192;

fn argb(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn image(w: usize, h: usize, pixels: Vec<u32>) -> Result<Image, Error> {
    if w == 0 || h == 0 || w * h > MAX_PIXELS || pixels.len() < w * h {
        return Err(Error::Corrupt);
    }
    Ok(Image { width: w as i32, height: h as i32, pixels })
}

pub fn decode(data: &[u8]) -> Result<Image, Error> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(data)
    } else if data.starts_with(&[0xFF, 0xD8]) {
        jpeg(data)
    } else if data.starts_with(b"qoif") {
        qoi(data)
    } else if data.starts_with(b"BM") {
        bmp(data)
    } else if data.starts_with(b"P6") || data.starts_with(b"P5") {
        ppm(data)
    } else {
        Err(Error::Format)
    }
}

fn be32(d: &[u8], at: usize) -> Result<u32, Error> {
    d.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or(Error::Corrupt)
}

fn le32(d: &[u8], at: usize) -> Result<u32, Error> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(Error::Corrupt)
}

fn le16(d: &[u8], at: usize) -> Result<u16, Error> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or(Error::Corrupt)
}

struct Png {
    width: usize,
    height: usize,
    depth: usize,
    color: u8,
    interlaced: bool,
    palette: Vec<[u8; 4]>,
    transparent: Option<[u16; 3]>,
}

impl Png {
    fn channels(&self) -> usize {
        match self.color {
            0 | 3 => 1,
            2 => 3,
            4 => 2,
            _ => 4,
        }
    }

    fn row_bytes(&self, w: usize) -> usize {
        (w * self.channels() * self.depth).div_ceil(8)
    }

    fn sample(&self, row: &[u8], x: usize, channel: usize) -> u16 {
        let c = self.channels();
        match self.depth {
            16 => {
                let i = (x * c + channel) * 2;
                u16::from_be_bytes([row[i], row[i + 1]])
            }
            8 => row[x * c + channel] as u16,
            d => {
                let bit = (x * c + channel) * d;
                let byte = row[bit / 8];
                ((byte >> (8 - d - bit % 8)) & ((1 << d) - 1) as u8) as u16
            }
        }
    }

    fn to8(&self, v: u16) -> u8 {
        match self.depth {
            16 => (v >> 8) as u8,
            8 => v as u8,
            d => (v as u32 * 255 / ((1u32 << d) - 1)) as u8,
        }
    }

    fn pixel(&self, row: &[u8], x: usize) -> u32 {
        let s = |ch| self.sample(row, x, ch);
        match self.color {
            3 => {
                let p = self.palette.get(s(0) as usize).copied().unwrap_or([0, 0, 0, 255]);
                argb(p[0], p[1], p[2], p[3])
            }
            0 => {
                let v = s(0);
                let a = if self.transparent.is_some_and(|t| t[0] == v) { 0 } else { 255 };
                let g = self.to8(v);
                argb(g, g, g, a)
            }
            4 => {
                let g = self.to8(s(0));
                argb(g, g, g, self.to8(s(1)))
            }
            2 => {
                let (r, g, b) = (s(0), s(1), s(2));
                let a = if self.transparent.is_some_and(|t| t == [r, g, b]) { 0 } else { 255 };
                argb(self.to8(r), self.to8(g), self.to8(b), a)
            }
            _ => argb(self.to8(s(0)), self.to8(s(1)), self.to8(s(2)), self.to8(s(3))),
        }
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn unfilter(data: &[u8], rows: usize, stride: usize, bpp: usize) -> Result<Vec<u8>, Error> {
    let mut out = vec![0u8; rows * stride];
    for y in 0..rows {
        let src = data.get(y * (stride + 1)..(y + 1) * (stride + 1)).ok_or(Error::Corrupt)?;
        let (filter, src) = (src[0], &src[1..]);
        let (done, rest) = out.split_at_mut(y * stride);
        let prev = if y == 0 { None } else { Some(&done[(y - 1) * stride..]) };
        let cur = &mut rest[..stride];
        for x in 0..stride {
            let a = if x >= bpp { cur[x - bpp] } else { 0 };
            let b = prev.map_or(0, |p| p[x]);
            let c = if x >= bpp { prev.map_or(0, |p| p[x - bpp]) } else { 0 };
            cur[x] = src[x].wrapping_add(match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => paeth(a, b, c),
                _ => return Err(Error::Corrupt),
            });
        }
    }
    Ok(out)
}

const ADAM7: [(usize, usize, usize, usize); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

fn png(data: &[u8]) -> Result<Image, Error> {
    let mut at = 8;
    let mut idat = Vec::new();
    let mut header: Option<Png> = None;
    while at + 8 <= data.len() {
        let len = be32(data, at)? as usize;
        let kind = &data[at + 4..at + 8];
        let body = data.get(at + 8..at + 8 + len).ok_or(Error::Corrupt)?;
        match kind {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err(Error::Corrupt);
                }
                header = Some(Png {
                    width: be32(body, 0)? as usize,
                    height: be32(body, 4)? as usize,
                    depth: body[8] as usize,
                    color: body[9],
                    interlaced: body[12] == 1,
                    palette: Vec::new(),
                    transparent: None,
                });
            }
            b"PLTE" => {
                if let Some(h) = header.as_mut() {
                    h.palette = body.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect();
                }
            }
            b"tRNS" => {
                if let Some(h) = header.as_mut() {
                    match h.color {
                        3 => body.iter().zip(h.palette.iter_mut()).for_each(|(&a, p)| p[3] = a),
                        0 if body.len() >= 2 => h.transparent = Some([u16::from_be_bytes([body[0], body[1]]); 3]),
                        2 if body.len() >= 6 => {
                            let v = |i: usize| u16::from_be_bytes([body[i], body[i + 1]]);
                            h.transparent = Some([v(0), v(2), v(4)]);
                        }
                        _ => {}
                    }
                }
            }
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    let h = header.ok_or(Error::Corrupt)?;
    if !matches!(h.depth, 1 | 2 | 4 | 8 | 16) || !matches!(h.color, 0 | 2 | 3 | 4 | 6) {
        return Err(Error::Unsupported);
    }
    if h.width * h.height > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).map_err(|_| Error::Corrupt)?;
    let bpp = (h.channels() * h.depth).div_ceil(8);
    let mut pixels = vec![0u32; h.width * h.height];
    if !h.interlaced {
        let stride = h.row_bytes(h.width);
        let rows = unfilter(&raw, h.height, stride, bpp)?;
        for y in 0..h.height {
            let row = &rows[y * stride..(y + 1) * stride];
            for x in 0..h.width {
                pixels[y * h.width + x] = h.pixel(row, x);
            }
        }
    } else {
        let mut offset = 0;
        for &(x0, y0, dx, dy) in ADAM7.iter() {
            let pw = (h.width + dx - 1 - x0) / dx;
            let ph = (h.height + dy - 1 - y0) / dy;
            if pw == 0 || ph == 0 {
                continue;
            }
            let stride = h.row_bytes(pw);
            let rows = unfilter(raw.get(offset..).ok_or(Error::Corrupt)?, ph, stride, bpp)?;
            offset += ph * (stride + 1);
            for py in 0..ph {
                let row = &rows[py * stride..(py + 1) * stride];
                for px in 0..pw {
                    pixels[(y0 + py * dy) * h.width + x0 + px * dx] = h.pixel(row, px);
                }
            }
        }
    }
    image(h.width, h.height, pixels)
}

fn jpeg(data: &[u8]) -> Result<Image, Error> {
    use zune_core::bytestream::ZCursor;
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::DecoderOptions;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB).set_max_width(8192).set_max_height(8192);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(data), options);
    let rgb = decoder.decode().map_err(|_| Error::Corrupt)?;
    let info = decoder.info().ok_or(Error::Corrupt)?;
    let (w, h) = (info.width as usize, info.height as usize);
    let pixels = rgb.chunks_exact(3).map(|p| argb(p[0], p[1], p[2], 255)).collect();
    image(w, h, pixels)
}

fn qoi(data: &[u8]) -> Result<Image, Error> {
    let (w, h) = (be32(data, 4)? as usize, be32(data, 8)? as usize);
    if w * h > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mut pixels = Vec::with_capacity(w * h);
    let mut seen = [[0u8; 4]; 64];
    let mut px = [0u8, 0, 0, 255];
    let mut at = 14;
    let hash = |p: [u8; 4]| (p[0] as usize * 3 + p[1] as usize * 5 + p[2] as usize * 7 + p[3] as usize * 11) % 64;
    while pixels.len() < w * h {
        let b = *data.get(at).ok_or(Error::Corrupt)?;
        at += 1;
        let mut run = 1;
        match b {
            0xFE => {
                px[..3].copy_from_slice(data.get(at..at + 3).ok_or(Error::Corrupt)?);
                at += 3;
            }
            0xFF => {
                px.copy_from_slice(data.get(at..at + 4).ok_or(Error::Corrupt)?);
                at += 4;
            }
            _ => match b >> 6 {
                0 => px = seen[b as usize & 63],
                1 => {
                    px[0] = px[0].wrapping_add((b >> 4 & 3).wrapping_sub(2));
                    px[1] = px[1].wrapping_add((b >> 2 & 3).wrapping_sub(2));
                    px[2] = px[2].wrapping_add((b & 3).wrapping_sub(2));
                }
                2 => {
                    let n = *data.get(at).ok_or(Error::Corrupt)?;
                    at += 1;
                    let dg = (b & 63).wrapping_sub(32);
                    px[0] = px[0].wrapping_add(dg.wrapping_sub(8).wrapping_add(n >> 4));
                    px[1] = px[1].wrapping_add(dg);
                    px[2] = px[2].wrapping_add(dg.wrapping_sub(8).wrapping_add(n & 15));
                }
                _ => run = (b & 63) as usize + 1,
            },
        }
        seen[hash(px)] = px;
        for _ in 0..run.min(w * h - pixels.len()) {
            pixels.push(argb(px[0], px[1], px[2], px[3]));
        }
    }
    image(w, h, pixels)
}

fn bmp(data: &[u8]) -> Result<Image, Error> {
    let offset = le32(data, 10)? as usize;
    let w = le32(data, 18)? as i32;
    let raw_h = le32(data, 22)? as i32;
    let bits = le16(data, 28)?;
    let compression = le32(data, 30)?;
    if !(bits == 24 || bits == 32) || !(compression == 0 || compression == 3) || w <= 0 {
        return Err(Error::Unsupported);
    }
    let (w, h, flip) = (w as usize, raw_h.unsigned_abs() as usize, raw_h > 0);
    if w * h > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let bytes = bits as usize / 8;
    let stride = (w * bytes).div_ceil(4) * 4;
    let mut pixels = vec![0u32; w * h];
    for y in 0..h {
        let src_y = if flip { h - 1 - y } else { y };
        let row = data.get(offset + src_y * stride..offset + src_y * stride + w * bytes).ok_or(Error::Corrupt)?;
        for x in 0..w {
            let p = &row[x * bytes..];
            let a = if bytes == 4 && p[3] != 0 { p[3] } else { 255 };
            pixels[y * w + x] = argb(p[2], p[1], p[0], a);
        }
    }
    image(w, h, pixels)
}

fn ppm(data: &[u8]) -> Result<Image, Error> {
    let gray = data[1] == b'5';
    let mut fields = [0usize; 3];
    let mut at = 2;
    for f in fields.iter_mut() {
        loop {
            match data.get(at) {
                Some(b'#') => {
                    while data.get(at).is_some_and(|&c| c != b'\n') {
                        at += 1;
                    }
                }
                Some(c) if c.is_ascii_whitespace() => at += 1,
                Some(_) => break,
                None => return Err(Error::Corrupt),
            }
        }
        while let Some(c) = data.get(at).filter(|c| c.is_ascii_digit()) {
            *f = *f * 10 + (c - b'0') as usize;
            at += 1;
        }
    }
    at += 1;
    let [w, h, max] = fields;
    if max == 0 || max > 255 {
        return Err(Error::Unsupported);
    }
    if w * h > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let bytes = if gray { 1 } else { 3 };
    let body = data.get(at..at + w * h * bytes).ok_or(Error::Corrupt)?;
    let scale = |v: u8| (v as usize * 255 / max) as u8;
    let pixels = body
        .chunks_exact(bytes)
        .map(|p| if gray { argb(scale(p[0]), scale(p[0]), scale(p[0]), 255) } else { argb(scale(p[0]), scale(p[1]), scale(p[2]), 255) })
        .collect();
    image(w, h, pixels)
}

pub fn encode_qoi(img: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.pixels.len() * 2 + 22);
    out.extend_from_slice(b"qoif");
    out.extend_from_slice(&(img.width as u32).to_be_bytes());
    out.extend_from_slice(&(img.height as u32).to_be_bytes());
    out.extend_from_slice(&[4, 0]);
    let mut seen = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut run = 0u8;
    let hash = |p: [u8; 4]| (p[0] as usize * 3 + p[1] as usize * 5 + p[2] as usize * 7 + p[3] as usize * 11) % 64;
    let n = img.pixels.len();
    for (i, &c) in img.pixels.iter().enumerate() {
        let px = [(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8];
        if px == prev {
            run += 1;
            if run == 62 || i == n - 1 {
                out.push(0xC0 | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(0xC0 | (run - 1));
            run = 0;
        }
        let h = hash(px);
        if seen[h] == px {
            out.push(h as u8);
        } else {
            seen[h] = px;
            if px[3] == prev[3] {
                let dr = px[0].wrapping_sub(prev[0]) as i8;
                let dg = px[1].wrapping_sub(prev[1]) as i8;
                let db = px[2].wrapping_sub(prev[2]) as i8;
                let (dr_dg, db_dg) = (dr.wrapping_sub(dg), db.wrapping_sub(dg));
                if (-2..2).contains(&dr) && (-2..2).contains(&dg) && (-2..2).contains(&db) {
                    out.push(0x40 | ((dr + 2) as u8) << 4 | ((dg + 2) as u8) << 2 | (db + 2) as u8);
                } else if (-32..32).contains(&dg) && (-8..8).contains(&dr_dg) && (-8..8).contains(&db_dg) {
                    out.push(0x80 | (dg + 32) as u8);
                    out.push(((dr_dg + 8) as u8) << 4 | (db_dg + 8) as u8);
                } else {
                    out.extend_from_slice(&[0xFE, px[0], px[1], px[2]]);
                }
            } else {
                out.extend_from_slice(&[0xFF, px[0], px[1], px[2], px[3]]);
            }
        }
        prev = px;
    }
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    out
}
