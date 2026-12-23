use sys_widgets::{BoxStyle, Fill};
use vise::text::{Align, Weight};
use vise::{Color, Radii};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Len {
    Auto,
    Px(i32),
    Pct(i32),
}

impl Len {
    pub fn resolve(self, parent: i32) -> Option<i32> {
        match self {
            Len::Auto => None,
            Len::Px(v) => Some(v),
            Len::Pct(p) => Some(parent * p / 100),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Items {
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justify {
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

pub const AUTO_LEFT: u8 = 1;
pub const AUTO_RIGHT: u8 = 2;
pub const AUTO_TOP: u8 = 4;
pub const AUTO_BOTTOM: u8 = 8;

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub look: BoxStyle,
    pub visible: bool,
    pub dir: Dir,
    pub items: Items,
    pub justify: Justify,
    pub gap: i32,
    pub padding: [i32; 4],
    pub margin: [i32; 4],
    pub margin_auto: u8,
    pub width: Len,
    pub height: Len,
    pub grow: i32,
    pub basis_zero: bool,
    pub top: Option<Len>,
    pub right: Option<Len>,
    pub bottom: Option<Len>,
    pub left: Option<Len>,
    pub color: Option<Color>,
    pub font_size: Option<u16>,
    pub weight: Option<Weight>,
    pub align: Option<Align>,
    pub opacity: u8,
    pub clip: bool,
    pub transition: u16,
}

impl Style {
    pub const DEFAULT: Style = Style {
        look: BoxStyle { fill: Fill::None, radius: Radii { tl: 0, tr: 0, br: 0, bl: 0 }, border: 0, border_color: Color(0), shadow: None },
        visible: true,
        dir: Dir::Row,
        items: Items::Stretch,
        justify: Justify::Start,
        gap: 0,
        padding: [0; 4],
        margin: [0; 4],
        margin_auto: 0,
        width: Len::Auto,
        height: Len::Auto,
        grow: 0,
        basis_zero: false,
        top: None,
        right: None,
        bottom: None,
        left: None,
        color: None,
        font_size: None,
        weight: None,
        align: None,
        opacity: 255,
        clip: false,
        transition: 0,
    };

    pub fn main_len(&self, dir: Dir) -> Len {
        if dir == Dir::Row { self.width } else { self.height }
    }

    pub fn cross_len(&self, dir: Dir) -> Len {
        if dir == Dir::Row { self.height } else { self.width }
    }

    pub fn pad_main(&self, dir: Dir) -> i32 {
        if dir == Dir::Row { self.padding[1] + self.padding[3] } else { self.padding[0] + self.padding[2] }
    }

    pub fn pad_cross(&self, dir: Dir) -> i32 {
        if dir == Dir::Row { self.padding[0] + self.padding[2] } else { self.padding[1] + self.padding[3] }
    }

    pub fn margin_main(&self, dir: Dir) -> (i32, i32) {
        if dir == Dir::Row { (self.margin[3], self.margin[1]) } else { (self.margin[0], self.margin[2]) }
    }

    pub fn margin_cross(&self, dir: Dir) -> (i32, i32) {
        if dir == Dir::Row { (self.margin[0], self.margin[2]) } else { (self.margin[3], self.margin[1]) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Inherited {
    pub color: Color,
    pub font_size: u16,
    pub weight: Weight,
    pub align: Align,
}

impl Inherited {
    pub fn apply(self, s: &Style) -> Inherited {
        Inherited {
            color: s.color.unwrap_or(self.color),
            font_size: s.font_size.unwrap_or(self.font_size),
            weight: s.weight.unwrap_or(self.weight),
            align: s.align.unwrap_or(self.align),
        }
    }
}
