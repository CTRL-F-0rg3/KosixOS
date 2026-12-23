use std::sync::Arc;

use vise::Weight;

use crate::color::Color32;
use crate::emath::{Pos2, Rect, Vec2, pos2, vec2};
use crate::style::{FontFamily, FontId, Style, TextStyle};

/// Everything needed to draw one run of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextFormat {
    pub font_id: FontId,
    pub strong: bool,
    pub color: Color32,
    pub background: Color32,
    pub underline: bool,
    pub strikethrough: bool,
}

impl TextFormat {
    pub fn simple(font_id: FontId, color: Color32) -> TextFormat {
        TextFormat { font_id, strong: false, color, background: Color32::TRANSPARENT, underline: false, strikethrough: false }
    }

    pub(crate) fn size(&self) -> u16 {
        self.font_id.size.round().clamp(6.0, 200.0) as u16
    }

    pub(crate) fn weight(&self) -> Weight {
        match (self.font_id.family, self.strong) {
            (FontFamily::Monospace, false) => Weight::Mono,
            (FontFamily::Monospace, true) => Weight::MonoBold,
            (FontFamily::Proportional, false) => Weight::Regular,
            (FontFamily::Proportional, true) => Weight::Bold,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    /// Offset of the first char of this row in the laid out text.
    pub char_start: usize,
    pub rect: Rect,
    pub ends_with_newline: bool,
}

/// Text laid out into rows, positioned relative to (0, 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Galley {
    pub text: String,
    pub format: TextFormat,
    pub rows: Vec<Row>,
    pub rect: Rect,
    pub row_height: f32,
}

impl Galley {
    pub fn size(&self) -> Vec2 {
        self.rect.size()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub(crate) fn measure_chars(&self, row: &Row, chars: usize) -> f32 {
        let s: String = row.text.chars().take(chars).collect();
        vise::text::measure(&s, self.format.size(), self.format.weight()) as f32
    }

    /// Position of the caret before char `index`, relative to the galley.
    pub fn pos_from_char(&self, index: usize) -> Rect {
        let mut last = None;
        for row in &self.rows {
            let len = row.text.chars().count();
            if index <= row.char_start + len {
                let x = self.measure_chars(row, index - row.char_start);
                return Rect::from_min_size(pos2(row.rect.min.x + x, row.rect.min.y), vec2(0.0, self.row_height));
            }
            last = Some(row);
        }
        match last {
            Some(row) => Rect::from_min_size(pos2(row.rect.max.x, row.rect.min.y), vec2(0.0, self.row_height)),
            None => Rect::from_min_size(Pos2::ZERO, vec2(0.0, self.row_height)),
        }
    }

    /// The char index closest to `pos`, relative to the galley.
    pub fn char_at(&self, pos: Pos2) -> usize {
        let Some(row) = self.rows.iter().find(|r| pos.y < r.rect.max.y).or(self.rows.last()) else { return 0 };
        let mut best = (0, f32::INFINITY);
        let len = row.text.chars().count();
        for i in 0..=len {
            let d = (self.measure_chars(row, i) - pos.x).abs();
            if d < best.1 {
                best = (i, d);
            }
        }
        row.char_start + best.0
    }

    pub fn row_of_char(&self, index: usize) -> usize {
        self.rows.iter().rposition(|r| r.char_start <= index).unwrap_or(0)
    }
}

pub fn row_height(font_id: FontId) -> f32 {
    let f = TextFormat::simple(font_id, Color32::WHITE);
    vise::text::metrics(f.size(), f.weight()).height as f32
}

pub fn text_width(text: &str, format: &TextFormat) -> f32 {
    vise::text::measure(text, format.size(), format.weight()) as f32
}

fn split_long(word: &str, format: &TextFormat, width: f32) -> usize {
    let mut taken = 0;
    let mut s = String::new();
    for c in word.chars() {
        s.push(c);
        if text_width(&s, format) > width && taken > 0 {
            break;
        }
        taken += c.len_utf8();
    }
    taken.max(word.chars().next().map_or(0, char::len_utf8))
}

/// Breaks `text` into rows no wider than `wrap_width` (at spaces when possible).
pub fn layout(text: String, format: TextFormat, wrap_width: Option<f32>) -> Arc<Galley> {
    let h = vise::text::metrics(format.size(), format.weight()).height as f32;
    let mut rows = Vec::new();
    let mut chars = 0usize;
    let mut y = 0.0;
    let mut push = |rows: &mut Vec<Row>, line: &str, chars: &mut usize, newline: bool| {
        let w = text_width(line, &format);
        rows.push(Row { text: line.to_string(), char_start: *chars, rect: Rect::from_min_size(pos2(0.0, y), vec2(w, h)), ends_with_newline: newline });
        *chars += line.chars().count() + newline as usize;
        y += h;
    };
    let paragraphs: Vec<&str> = text.split('\n').collect();
    for (pi, para) in paragraphs.iter().enumerate() {
        let newline = pi + 1 < paragraphs.len();
        let Some(width) = wrap_width.filter(|w| w.is_finite() && *w > 0.0) else {
            push(&mut rows, para, &mut chars, newline);
            continue;
        };
        let mut rest: &str = para;
        loop {
            if text_width(rest, &format) <= width {
                push(&mut rows, rest, &mut chars, newline);
                break;
            }
            let mut cut = 0;
            for (i, c) in rest.char_indices() {
                if c == ' ' {
                    if text_width(&rest[..i], &format) > width {
                        break;
                    }
                    cut = i + 1;
                }
            }
            if cut == 0 {
                cut = split_long(rest, &format, width);
            }
            let (line, tail) = rest.split_at(cut);
            push(&mut rows, line, &mut chars, false);
            rest = tail;
            if rest.is_empty() {
                break;
            }
        }
    }
    let w = rows.iter().fold(0.0f32, |m, r| m.max(r.rect.width()));
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(w, h * rows.len().max(1) as f32));
    Arc::new(Galley { text, format, rows, rect, row_height: h })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichText {
    text: String,
    size: Option<f32>,
    family: Option<FontFamily>,
    text_style: Option<TextStyle>,
    color: Option<Color32>,
    background: Color32,
    strong: bool,
    weak: bool,
    underline: bool,
    strikethrough: bool,
    code: bool,
}

impl RichText {
    pub fn new(text: impl Into<String>) -> RichText {
        RichText { text: text.into(), ..RichText::default() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    pub fn family(mut self, family: FontFamily) -> Self {
        self.family = Some(family);
        self
    }

    pub fn font(mut self, font: FontId) -> Self {
        self.size = Some(font.size);
        self.family = Some(font.family);
        self
    }

    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.text_style = Some(style);
        self
    }

    pub fn heading(self) -> Self {
        self.text_style(TextStyle::Heading).strong()
    }

    pub fn small(self) -> Self {
        self.text_style(TextStyle::Small)
    }

    pub fn monospace(self) -> Self {
        self.text_style(TextStyle::Monospace)
    }

    pub fn code(mut self) -> Self {
        self.code = true;
        self.text_style(TextStyle::Monospace)
    }

    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    pub fn weak(mut self) -> Self {
        self.weak = true;
        self
    }

    /// No italic face ships with KosixOS; kept for API compatibility.
    pub fn italics(self) -> Self {
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    pub fn color(mut self, color: impl Into<Color32>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn background_color(mut self, color: impl Into<Color32>) -> Self {
        self.background = color.into();
        self
    }

    pub(crate) fn format(&self, style: &Style, default_style: TextStyle, default_color: Color32) -> TextFormat {
        let base = match self.text_style {
            Some(s) => style.font_id(s),
            None if default_style == TextStyle::Body => style.body_font(),
            None => style.font_id(default_style),
        };
        let font_id = FontId { size: self.size.unwrap_or(base.size), family: self.family.unwrap_or(base.family) };
        let v = &style.visuals;
        let color = match self.color {
            Some(c) => c,
            None if self.strong => v.override_text_color.unwrap_or(v.strong_text_color()),
            None if self.weak => v.weak_text_color(),
            None => default_color,
        };
        let background = if self.code && self.background.a() == 0 { v.code_bg_color } else { self.background };
        TextFormat { font_id, strong: self.strong || self.text_style == Some(TextStyle::Heading), color, background, underline: self.underline, strikethrough: self.strikethrough }
    }
}

impl From<&str> for RichText {
    fn from(s: &str) -> RichText {
        RichText::new(s)
    }
}

impl From<String> for RichText {
    fn from(s: String) -> RichText {
        RichText::new(s)
    }
}

impl From<&String> for RichText {
    fn from(s: &String) -> RichText {
        RichText::new(s.clone())
    }
}

/// Text a widget shows: plain, rich or already laid out.
#[derive(Clone, Debug, PartialEq)]
pub enum WidgetText {
    Rich(RichText),
    Galley(Arc<Galley>),
}

impl WidgetText {
    pub fn text(&self) -> &str {
        match self {
            WidgetText::Rich(r) => r.text(),
            WidgetText::Galley(g) => &g.text,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text().is_empty()
    }

    pub fn into_galley(self, style: &Style, wrap_width: Option<f32>, default_style: TextStyle, default_color: Color32) -> Arc<Galley> {
        match self {
            WidgetText::Rich(r) => {
                let format = r.format(style, default_style, default_color);
                layout(r.text, format, wrap_width)
            }
            WidgetText::Galley(g) => g,
        }
    }

    pub(crate) fn map_rich(self, f: impl FnOnce(RichText) -> RichText) -> WidgetText {
        match self {
            WidgetText::Rich(r) => WidgetText::Rich(f(r)),
            g => g,
        }
    }
}

impl Default for WidgetText {
    fn default() -> WidgetText {
        WidgetText::Rich(RichText::default())
    }
}

impl From<&str> for WidgetText {
    fn from(s: &str) -> WidgetText {
        WidgetText::Rich(RichText::new(s))
    }
}

impl From<&String> for WidgetText {
    fn from(s: &String) -> WidgetText {
        WidgetText::Rich(RichText::new(s.clone()))
    }
}

impl From<String> for WidgetText {
    fn from(s: String) -> WidgetText {
        WidgetText::Rich(RichText::new(s))
    }
}

impl From<RichText> for WidgetText {
    fn from(r: RichText) -> WidgetText {
        WidgetText::Rich(r)
    }
}

impl From<Arc<Galley>> for WidgetText {
    fn from(g: Arc<Galley>) -> WidgetText {
        WidgetText::Galley(g)
    }
}
