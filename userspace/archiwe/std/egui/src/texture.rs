use crate::color::Color32;
use crate::context::Context;
use crate::emath::{Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextureId(pub u64);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorImage {
    pub size: [usize; 2],
    pub pixels: Vec<Color32>,
}

impl ColorImage {
    pub fn new(size: [usize; 2], color: Color32) -> ColorImage {
        ColorImage { size, pixels: vec![color; size[0] * size[1]] }
    }

    pub fn from_rgba_unmultiplied(size: [usize; 2], rgba: &[u8]) -> ColorImage {
        let pixels = rgba.chunks_exact(4).map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])).collect();
        ColorImage { size, pixels }
    }

    pub fn from_rgb(size: [usize; 2], rgb: &[u8]) -> ColorImage {
        let pixels = rgb.chunks_exact(3).map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect();
        ColorImage { size, pixels }
    }

    /// From a vise image (ARGB words), e.g. one decoded by the system image loaders.
    pub fn from_vise(img: &vise::Image) -> ColorImage {
        let pixels = img.pixels.iter().map(|&p| Color32::from(vise::Color(p))).collect();
        ColorImage { size: [img.width as usize, img.height as usize], pixels }
    }

    pub fn width(&self) -> usize {
        self.size[0]
    }

    pub fn height(&self) -> usize {
        self.size[1]
    }

    pub(crate) fn to_vise(&self) -> vise::Image {
        let mut img = vise::Image::new(self.size[0] as i32, self.size[1] as i32, 0);
        for (d, s) in img.pixels.iter_mut().zip(&self.pixels) {
            *d = vise::Color::from(*s).0;
        }
        img
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureFilter {
    #[default]
    Linear,
    Nearest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureOptions {
    pub magnification: TextureFilter,
    pub minification: TextureFilter,
}

impl TextureOptions {
    pub const LINEAR: TextureOptions = TextureOptions { magnification: TextureFilter::Linear, minification: TextureFilter::Linear };
    pub const NEAREST: TextureOptions = TextureOptions { magnification: TextureFilter::Nearest, minification: TextureFilter::Nearest };
}

/// Keeps a texture alive; it is freed when the last handle is dropped.
pub struct TextureHandle {
    ctx: Context,
    id: TextureId,
    size: [usize; 2],
    name: String,
}

impl TextureHandle {
    pub(crate) fn new(ctx: Context, id: TextureId, size: [usize; 2], name: String) -> TextureHandle {
        TextureHandle { ctx, id, size, name }
    }

    pub fn id(&self) -> TextureId {
        self.id
    }

    pub fn size(&self) -> [usize; 2] {
        self.size
    }

    pub fn size_vec2(&self) -> Vec2 {
        vec2(self.size[0] as f32, self.size[1] as f32)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set(&mut self, image: ColorImage, _options: TextureOptions) {
        self.set_vise(image.to_vise());
    }

    /// KosixOS: replaces the pixels with a vise image, without conversion.
    pub fn set_vise(&mut self, image: vise::Image) {
        self.size = [image.width as usize, image.height as usize];
        self.ctx.replace_texture(self.id, image);
    }
}

impl Clone for TextureHandle {
    fn clone(&self) -> TextureHandle {
        self.ctx.retain_texture(self.id);
        TextureHandle { ctx: self.ctx.clone(), id: self.id, size: self.size, name: self.name.clone() }
    }
}

impl Drop for TextureHandle {
    fn drop(&mut self) {
        self.ctx.release_texture(self.id);
    }
}

impl From<&TextureHandle> for (TextureId, Vec2) {
    fn from(t: &TextureHandle) -> (TextureId, Vec2) {
        (t.id, t.size_vec2())
    }
}
