use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Debug, Default)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Image {
    pub fn new(width: i32, height: i32, fill: u32) -> Self {
        Image { width, height, pixels: vec![fill; (width.max(0) * height.max(0)) as usize] }
    }

    #[inline(always)]
    pub fn at(&self, x: i32, y: i32) -> u32 {
        self.pixels[(y * self.width + x) as usize]
    }

    pub fn downscale2(&self) -> Image {
        let (w, h) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut out = Image::new(w, h, 0);
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = ((x * 2).min(self.width - 2).max(0), (y * 2).min(self.height - 2).max(0));
                let p = [self.at(sx, sy), self.at(sx + 1, sy), self.at(sx, sy + 1), self.at(sx + 1, sy + 1)];
                let rb: u32 = p.iter().map(|v| v & 0x00FF_00FF).sum::<u32>() >> 2;
                let g: u32 = p.iter().map(|v| v & 0x0000_FF00).sum::<u32>() >> 2;
                out.pixels[(y * w + x) as usize] = 0xFF00_0000 | (rb & 0x00FF_00FF) | (g & 0x0000_FF00);
            }
        }
        out
    }

    pub fn upscale_to(&self, width: i32, height: i32) -> Image {
        let mut out = Image::new(width, height, 0);
        let fx = ((self.width as i64) << 16) / width.max(1) as i64;
        let fy = ((self.height as i64) << 16) / height.max(1) as i64;
        for y in 0..height {
            let syf = ((y as i64 * fy) + (fy >> 1) - 0x8000).max(0);
            let sy = ((syf >> 16) as i32).min(self.height - 1);
            let sy1 = (sy + 1).min(self.height - 1);
            let ty = ((syf >> 8) & 0xFF) as u32;
            for x in 0..width {
                let sxf = ((x as i64 * fx) + (fx >> 1) - 0x8000).max(0);
                let sx = ((sxf >> 16) as i32).min(self.width - 1);
                let sx1 = (sx + 1).min(self.width - 1);
                let tx = ((sxf >> 8) & 0xFF) as u32;
                let top = crate::color::blend(self.at(sx, sy), self.at(sx1, sy), tx);
                let bot = crate::color::blend(self.at(sx, sy1), self.at(sx1, sy1), tx);
                out.pixels[(y * width + x) as usize] = crate::color::blend(top, bot, ty);
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct Mask {
    pub width: i32,
    pub height: i32,
    pub data: Vec<u8>,
}

impl Mask {
    pub fn new(width: i32, height: i32) -> Self {
        Mask { width, height, data: vec![0; (width.max(0) * height.max(0)) as usize] }
    }

    #[inline(always)]
    pub fn at(&self, x: i32, y: i32) -> u8 {
        self.data[(y * self.width + x) as usize]
    }
}
