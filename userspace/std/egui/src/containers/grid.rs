use crate::emath::{Align, Pos2, Rect, Vec2, pos2, vec2};
use crate::id::Id;
use crate::layout::Layout;
use crate::response::{InnerResponse, Sense};
use crate::shape::{Painter, Shape, ShapeIdx};
use crate::ui::Ui;

#[derive(Clone, Debug, Default, PartialEq)]
struct GridState {
    widths: Vec<f32>,
    heights: Vec<f32>,
}

pub(crate) struct GridLayout {
    origin: Pos2,
    spacing: Vec2,
    prev: GridState,
    now: GridState,
    col: usize,
    row: usize,
    pub(crate) row_y: f32,
    row_h: f32,
    min_col_width: f32,
    max_col_width: f32,
    min_row_height: f32,
    striped: bool,
    stripe: crate::Color32,
    row_bg: Option<ShapeIdx>,
}

impl GridLayout {
    fn width(&self, c: usize) -> f32 {
        let p = self.prev.widths.get(c).copied().unwrap_or(0.0);
        let n = self.now.widths.get(c).copied().unwrap_or(0.0);
        p.max(n).max(self.min_col_width).min(self.max_col_width)
    }

    pub(crate) fn cell_x(&self) -> f32 {
        self.origin.x + (0..self.col).map(|c| self.width(c) + self.spacing.x).sum::<f32>()
    }

    fn total_width(&self) -> f32 {
        let n = self.prev.widths.len().max(self.now.widths.len());
        (0..n).map(|c| self.width(c)).sum::<f32>() + self.spacing.x * n.saturating_sub(1) as f32
    }

    pub(crate) fn place(&mut self, size: Vec2, band_min: f32) -> Rect {
        let band = self.prev.heights.get(self.row).copied().unwrap_or(0.0).max(band_min).max(self.min_row_height).max(size.y);
        let y = Align::Center.align_size_within_range(size.y, crate::emath::Rangef::new(self.row_y, self.row_y + band)).min;
        Rect::from_min_size(pos2(self.cell_x(), y), size)
    }

    pub(crate) fn advance(&mut self, rect: Rect) {
        if self.now.widths.len() <= self.col {
            self.now.widths.resize(self.col + 1, 0.0);
        }
        self.now.widths[self.col] = self.now.widths[self.col].max(rect.max.x - self.cell_x());
        self.row_h = self.row_h.max(rect.max.y - self.row_y).max(self.min_row_height);
        self.col += 1;
    }

    pub(crate) fn end_row(&mut self, painter: &Painter, _spacing_y: f32) {
        let h = self.row_h.max(self.min_row_height);
        if self.striped && self.row % 2 == 1 && let Some(idx) = self.row_bg {
            let r = Rect::from_min_size(pos2(self.origin.x - 4.0, self.row_y - self.spacing.y * 0.5), vec2(self.total_width() + 8.0, h + self.spacing.y));
            painter.set(idx, Shape::rect_filled(r, 4.0, self.stripe));
        }
        if self.now.heights.len() <= self.row {
            self.now.heights.resize(self.row + 1, 0.0);
        }
        self.now.heights[self.row] = h;
        self.row_y += h + self.spacing.y;
        self.row += 1;
        self.col = 0;
        self.row_h = 0.0;
        self.row_bg = Some(painter.add(Shape::Noop));
    }
}

/// Lines widgets up in columns; call [`Ui::end_row`] after each row.
pub struct Grid {
    id_salt: Id,
    num_columns: Option<usize>,
    striped: Option<bool>,
    spacing: Option<Vec2>,
    min_col_width: Option<f32>,
    max_col_width: f32,
    min_row_height: Option<f32>,
}

impl Grid {
    pub fn new(id_salt: impl std::hash::Hash) -> Grid {
        Grid { id_salt: Id::new(id_salt), num_columns: None, striped: None, spacing: None, min_col_width: None, max_col_width: f32::INFINITY, min_row_height: None }
    }

    pub fn num_columns(mut self, n: usize) -> Self {
        self.num_columns = Some(n);
        self
    }

    pub fn striped(mut self, v: bool) -> Self {
        self.striped = Some(v);
        self
    }

    pub fn spacing(mut self, s: impl Into<Vec2>) -> Self {
        self.spacing = Some(s.into());
        self
    }

    pub fn min_col_width(mut self, w: f32) -> Self {
        self.min_col_width = Some(w);
        self
    }

    pub fn max_col_width(mut self, w: f32) -> Self {
        self.max_col_width = w;
        self
    }

    pub fn min_row_height(mut self, h: f32) -> Self {
        self.min_row_height = Some(h);
        self
    }

    pub fn start_row(self, _row: usize) -> Self {
        self
    }

    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let id = ui.id().with(self.id_salt);
        let prev: GridState = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let s = ui.style().clone();
        let avail = ui.available_rect_before_wrap();
        let mut child = ui.new_child(avail, Layout::left_to_right(Align::Center));
        let spacing = self.spacing.unwrap_or(vec2(s.spacing.item_spacing.x * 2.0, s.spacing.item_spacing.y));
        let row_bg = Some(child.painter().add(Shape::Noop));
        let _ = self.num_columns;
        child.grid = Some(Box::new(GridLayout {
            origin: avail.min,
            spacing,
            prev: prev.clone(),
            now: GridState::default(),
            col: 0,
            row: 0,
            row_y: avail.min.y,
            row_h: 0.0,
            min_col_width: self.min_col_width.unwrap_or(s.spacing.interact_size.x),
            max_col_width: self.max_col_width,
            min_row_height: self.min_row_height.unwrap_or(s.spacing.interact_size.y),
            striped: self.striped.unwrap_or(s.visuals.striped),
            stripe: s.visuals.faint_bg_color,
            row_bg,
        }));
        let inner = add_contents(&mut child);
        let painter = child.painter().clone();
        let mut g = child.grid.take().expect("grid layout");
        if g.col > 0 {
            g.end_row(&painter, spacing.y);
        }
        let size = vec2(g.total_width(), (g.row_y - spacing.y - avail.min.y).max(0.0));
        if g.now != g.prev {
            ui.ctx().request_repaint();
        }
        let state = g.now.clone();
        ui.data_mut(|d| d.insert_temp(id, state));
        let rect = Rect::from_min_size(avail.min, size).union(child.min_rect());
        ui.advance_cursor_after_rect(rect);
        let response = ui.interact(rect, id, Sense::hover());
        InnerResponse::new(inner, response)
    }
}
