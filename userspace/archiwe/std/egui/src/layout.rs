use crate::emath::Align;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    LeftToRight,
    RightToLeft,
    #[default]
    TopDown,
    BottomUp,
}

impl Direction {
    pub fn is_horizontal(self) -> bool {
        matches!(self, Direction::LeftToRight | Direction::RightToLeft)
    }

    pub fn is_vertical(self) -> bool {
        !self.is_horizontal()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub main_dir: Direction,
    pub main_wrap: bool,
    pub main_align: Align,
    pub main_justify: bool,
    pub cross_align: Align,
    pub cross_justify: bool,
}

impl Default for Layout {
    fn default() -> Layout {
        Layout::top_down(Align::Min)
    }
}

impl Layout {
    pub fn left_to_right(valign: Align) -> Layout {
        Layout { main_dir: Direction::LeftToRight, main_wrap: false, main_align: Align::Min, main_justify: false, cross_align: valign, cross_justify: false }
    }

    pub fn right_to_left(valign: Align) -> Layout {
        Layout { main_dir: Direction::RightToLeft, main_align: Align::Max, ..Layout::left_to_right(valign) }
    }

    pub fn top_down(halign: Align) -> Layout {
        Layout { main_dir: Direction::TopDown, main_wrap: false, main_align: Align::Min, main_justify: false, cross_align: halign, cross_justify: false }
    }

    pub fn top_down_justified(halign: Align) -> Layout {
        Layout::top_down(halign).with_cross_justify(true)
    }

    pub fn bottom_up(halign: Align) -> Layout {
        Layout { main_dir: Direction::BottomUp, main_align: Align::Max, ..Layout::top_down(halign) }
    }

    pub fn centered_and_justified(main_dir: Direction) -> Layout {
        Layout { main_dir, main_wrap: false, main_align: Align::Center, main_justify: true, cross_align: Align::Center, cross_justify: true }
    }

    pub fn from_main_dir_and_cross_align(main_dir: Direction, cross_align: Align) -> Layout {
        Layout { main_dir, cross_align, ..Layout::top_down(Align::Min) }
    }

    pub fn with_main_wrap(mut self, wrap: bool) -> Layout {
        self.main_wrap = wrap;
        self
    }

    pub fn with_main_align(mut self, align: Align) -> Layout {
        self.main_align = align;
        self
    }

    pub fn with_main_justify(mut self, justify: bool) -> Layout {
        self.main_justify = justify;
        self
    }

    pub fn with_cross_align(mut self, align: Align) -> Layout {
        self.cross_align = align;
        self
    }

    pub fn with_cross_justify(mut self, justify: bool) -> Layout {
        self.cross_justify = justify;
        self
    }

    pub fn is_horizontal(&self) -> bool {
        self.main_dir.is_horizontal()
    }

    pub fn is_vertical(&self) -> bool {
        self.main_dir.is_vertical()
    }

    pub fn horizontal_align(&self) -> Align {
        if self.is_horizontal() { self.main_align } else { self.cross_align }
    }

    pub fn vertical_align(&self) -> Align {
        if self.is_vertical() { self.main_align } else { self.cross_align }
    }

    pub fn main_wrap(&self) -> bool {
        self.main_wrap
    }
}
