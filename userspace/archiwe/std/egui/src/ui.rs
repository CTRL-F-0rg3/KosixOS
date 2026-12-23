use std::sync::Arc;
use std::hash::Hash;
use std::ops::RangeInclusive;

use crate::containers::grid::GridLayout;
use crate::containers::{CollapsingHeader, CollapsingResponse, Frame, menu};
use crate::context::Context;
use crate::emath::{Align, Numeric, Pos2, Rect, Vec2, pos2, vec2};
use crate::id::{Id, LayerId};
use crate::input::InputState;
use crate::layout::{Direction, Layout};
use crate::response::{InnerResponse, Response, Sense};
use crate::shape::{Icon, Painter};
use crate::style::{Spacing, Style, TextStyle, Visuals};
use crate::text::{RichText, WidgetText};
use crate::texture::TextureId;
use crate::widgets::*;

/// Something that can be added to a [`Ui`].
pub trait Widget {
    fn ui(self, ui: &mut Ui) -> Response;
}

impl<F: FnOnce(&mut Ui) -> Response> Widget for F {
    fn ui(self, ui: &mut Ui) -> Response {
        self(ui)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWrapMode {
    Extend,
    Wrap,
    Truncate,
}

/// A region of the screen that places widgets one after another.
pub struct Ui {
    id: Id,
    next_auto: u64,
    ctx: Context,
    painter: Painter,
    style: Arc<Style>,
    layout: Layout,
    max_rect: Rect,
    min_rect: Rect,
    cursor: Pos2,
    row_height: f32,
    enabled: bool,
    wrap_mode: Option<TextWrapMode>,
    pub(crate) grid: Option<Box<GridLayout>>,
    pub(crate) menu: Option<Id>,
}

fn start_of(layout: &Layout, r: Rect) -> Pos2 {
    match layout.main_dir {
        Direction::LeftToRight | Direction::TopDown => r.min,
        Direction::RightToLeft => pos2(r.max.x, r.min.y),
        Direction::BottomUp => pos2(r.min.x, r.max.y),
    }
}

fn finite(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

impl Ui {
    pub fn new(ctx: Context, layer_id: LayerId, id: Id, max_rect: Rect, clip_rect: Rect) -> Ui {
        let style = ctx.style();
        let painter = Painter::new(ctx.clone(), layer_id, clip_rect);
        Ui::build(ctx, painter, style, id, max_rect, Layout::default())
    }

    fn build(ctx: Context, painter: Painter, style: Arc<Style>, id: Id, max_rect: Rect, layout: Layout) -> Ui {
        let cursor = start_of(&layout, max_rect);
        Ui {
            id,
            next_auto: 0,
            ctx,
            painter,
            style,
            layout,
            max_rect,
            min_rect: Rect::from_pos(cursor),
            cursor,
            row_height: 0.0,
            enabled: true,
            wrap_mode: None,
            grid: None,
            menu: None,
        }
    }

    /// A child placed in `max_rect`; call [`Ui::advance_cursor_after_rect`] with its `min_rect` afterwards.
    pub fn new_child(&mut self, max_rect: Rect, layout: Layout) -> Ui {
        self.next_auto += 1;
        let id = self.id.with(("child", self.next_auto));
        let mut child = Ui::build(self.ctx.clone(), self.painter.clone(), self.style.clone(), id, max_rect, layout);
        child.enabled = self.enabled;
        child.wrap_mode = self.wrap_mode;
        child.menu = self.menu;
        child
    }

    pub fn child_ui(&mut self, max_rect: Rect, layout: Layout) -> Ui {
        self.new_child(max_rect, layout)
    }

    pub fn child_ui_with_id_source(&mut self, max_rect: Rect, layout: Layout, salt: impl Hash) -> Ui {
        let mut child = self.new_child(max_rect, layout);
        child.id = self.id.with(salt);
        child
    }

    pub fn ctx(&self) -> &Context {
        &self.ctx
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn make_persistent_id(&self, salt: impl Hash) -> Id {
        self.id.with(salt)
    }

    pub fn next_auto_id(&self) -> Id {
        self.id.with(self.next_auto + 1)
    }

    pub fn skip_ahead_auto_ids(&mut self, n: usize) {
        self.next_auto += n as u64;
    }

    pub(crate) fn auto_id(&mut self) -> Id {
        self.next_auto += 1;
        self.id.with(self.next_auto)
    }

    pub fn style(&self) -> &Arc<Style> {
        &self.style
    }

    pub fn style_mut(&mut self) -> &mut Style {
        Arc::make_mut(&mut self.style)
    }

    pub fn set_style(&mut self, style: impl Into<Arc<Style>>) {
        self.style = style.into();
    }

    pub fn spacing(&self) -> &Spacing {
        &self.style.spacing
    }

    pub fn spacing_mut(&mut self) -> &mut Spacing {
        &mut self.style_mut().spacing
    }

    pub fn visuals(&self) -> &Visuals {
        &self.style.visuals
    }

    pub fn visuals_mut(&mut self) -> &mut Visuals {
        &mut self.style_mut().visuals
    }

    pub fn painter(&self) -> &Painter {
        &self.painter
    }

    pub fn painter_at(&self, rect: Rect) -> Painter {
        self.painter.with_clip_rect(rect)
    }

    pub fn layer_id(&self) -> LayerId {
        self.painter.layer_id()
    }

    pub fn clip_rect(&self) -> Rect {
        self.painter.clip_rect()
    }

    pub fn set_clip_rect(&mut self, rect: Rect) {
        self.painter.set_clip_rect(rect);
    }

    pub fn shrink_clip_rect(&mut self, rect: Rect) {
        let r = self.painter.clip_rect().intersect(rect);
        self.painter.set_clip_rect(r);
    }

    pub fn is_rect_visible(&self, rect: Rect) -> bool {
        self.clip_rect().intersects(rect)
    }

    pub fn is_visible(&self) -> bool {
        self.painter.is_visible()
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.painter.set_opacity(opacity);
    }

    pub fn multiply_opacity(&mut self, opacity: f32) {
        let o = self.painter.opacity() * opacity;
        self.painter.set_opacity(o);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled &= enabled;
        if !enabled {
            self.painter.set_opacity(self.painter.opacity() * 0.5);
        }
    }

    pub fn disable(&mut self) {
        self.set_enabled(false);
    }

    pub fn set_invisible(&mut self) {
        self.painter.set_opacity(0.0);
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn wrap_mode(&self) -> TextWrapMode {
        if let Some(m) = self.wrap_mode {
            return m;
        }
        if let Some(w) = self.style.wrap {
            return if w { TextWrapMode::Wrap } else { TextWrapMode::Extend };
        }
        if self.grid.is_some() {
            TextWrapMode::Extend
        } else if self.layout.is_vertical() || self.layout.main_wrap {
            TextWrapMode::Wrap
        } else {
            TextWrapMode::Extend
        }
    }

    pub fn set_wrap_mode(&mut self, mode: TextWrapMode) {
        self.wrap_mode = Some(mode);
    }

    pub fn wrap_text(&self) -> bool {
        self.wrap_mode() == TextWrapMode::Wrap
    }

    pub fn input<R>(&self, f: impl FnOnce(&InputState) -> R) -> R {
        self.ctx.input(f)
    }

    pub fn input_mut<R>(&self, f: impl FnOnce(&mut InputState) -> R) -> R {
        self.ctx.input_mut(f)
    }

    pub fn memory<R>(&self, f: impl FnOnce(&crate::memory::Memory) -> R) -> R {
        self.ctx.memory(f)
    }

    pub fn memory_mut<R>(&self, f: impl FnOnce(&mut crate::memory::Memory) -> R) -> R {
        self.ctx.memory_mut(f)
    }

    pub fn data<R>(&self, f: impl FnOnce(&crate::memory::IdTypeMap) -> R) -> R {
        self.ctx.data(f)
    }

    pub fn data_mut<R>(&self, f: impl FnOnce(&mut crate::memory::IdTypeMap) -> R) -> R {
        self.ctx.data_mut(f)
    }

    // ---- sizes -------------------------------------------------------

    pub fn max_rect(&self) -> Rect {
        self.max_rect
    }

    pub fn min_rect(&self) -> Rect {
        self.min_rect
    }

    pub fn min_size(&self) -> Vec2 {
        self.min_rect.size()
    }

    pub fn cursor(&self) -> Rect {
        self.available_rect_before_wrap()
    }

    pub fn next_widget_position(&self) -> Pos2 {
        self.cursor
    }

    pub fn available_rect_before_wrap(&self) -> Rect {
        let m = self.max_rect;
        if let Some(g) = &self.grid {
            return Rect::from_min_max(pos2(g.cell_x(), g.row_y), m.max);
        }
        match self.layout.main_dir {
            Direction::TopDown => Rect::from_min_max(pos2(m.min.x, self.cursor.y), m.max),
            Direction::BottomUp => Rect::from_min_max(m.min, pos2(m.max.x, self.cursor.y)),
            Direction::LeftToRight => Rect::from_min_max(self.cursor, m.max),
            Direction::RightToLeft => Rect::from_min_max(pos2(m.min.x, self.cursor.y), pos2(self.cursor.x, m.max.y)),
        }
    }

    pub fn available_size_before_wrap(&self) -> Vec2 {
        self.available_rect_before_wrap().size().max(Vec2::ZERO)
    }

    pub fn available_size(&self) -> Vec2 {
        if self.layout.is_horizontal() && self.layout.main_wrap {
            vec2(self.max_rect.width(), self.available_size_before_wrap().y)
        } else {
            self.available_size_before_wrap()
        }
    }

    pub fn available_width(&self) -> f32 {
        self.available_size().x
    }

    pub fn available_height(&self) -> f32 {
        self.available_size().y
    }

    pub fn set_max_width(&mut self, w: f32) {
        self.max_rect.max.x = self.max_rect.min.x + w;
    }

    pub fn set_max_height(&mut self, h: f32) {
        self.max_rect.max.y = self.max_rect.min.y + h;
    }

    pub fn set_min_width(&mut self, w: f32) {
        let r = Rect::from_min_size(self.max_rect.min, vec2(w, 0.0));
        self.min_rect = self.min_rect.union(r);
        if self.max_rect.width() < w {
            self.max_rect.max.x = self.max_rect.min.x + w;
        }
    }

    pub fn set_min_height(&mut self, h: f32) {
        let r = Rect::from_min_size(self.max_rect.min, vec2(0.0, h));
        self.min_rect = self.min_rect.union(r);
        if self.max_rect.height() < h {
            self.max_rect.max.y = self.max_rect.min.y + h;
        }
    }

    pub fn set_width(&mut self, w: f32) {
        self.set_min_width(w);
        self.set_max_width(w);
    }

    pub fn set_height(&mut self, h: f32) {
        self.set_min_height(h);
        self.set_max_height(h);
    }

    pub fn set_min_size(&mut self, s: Vec2) {
        self.set_min_width(s.x);
        self.set_min_height(s.y);
    }

    pub fn set_max_size(&mut self, s: Vec2) {
        self.set_max_width(s.x);
        self.set_max_height(s.y);
    }

    pub fn expand_to_include_rect(&mut self, r: Rect) {
        self.min_rect = self.min_rect.union(r);
    }

    pub fn expand_to_include_x(&mut self, x: f32) {
        self.min_rect.extend_with(pos2(x, self.min_rect.min.y));
    }

    pub fn expand_to_include_y(&mut self, y: f32) {
        self.min_rect.extend_with(pos2(self.min_rect.min.x, y));
    }

    // ---- placement ---------------------------------------------------

    fn place(&mut self, size: Vec2) -> Rect {
        let spacing = self.style.spacing.item_spacing;
        let band_min = self.style.spacing.interact_size.y;
        if let Some(g) = &mut self.grid {
            return g.place(size, band_min);
        }
        let avail = self.available_rect_before_wrap();
        let l = self.layout;
        match l.main_dir {
            Direction::TopDown | Direction::BottomUp => {
                let w = if l.cross_justify { finite(avail.width(), size.x) } else { size.x };
                let h = if l.main_justify { finite(avail.height(), size.y) } else { size.y };
                let x = l.cross_align.align_size_within_range(w, Rangef::new(avail.min.x, finite(avail.max.x, avail.min.x + w))).min;
                let y = if l.main_dir == Direction::TopDown { self.cursor.y } else { self.cursor.y - h };
                Rect::from_min_size(pos2(x, y), vec2(w, h))
            }
            Direction::LeftToRight | Direction::RightToLeft => {
                let start = start_of(&l, self.max_rect).x;
                let overflow = if l.main_dir == Direction::LeftToRight { self.cursor.x + size.x > self.max_rect.max.x } else { self.cursor.x - size.x < self.max_rect.min.x };
                if l.main_wrap && (self.cursor.x - start).abs() > 0.5 && overflow {
                    self.cursor.x = start;
                    self.cursor.y += self.row_height.max(band_min) + spacing.y;
                    self.row_height = 0.0;
                }
                let w = if l.main_justify { finite(self.available_rect_before_wrap().width(), size.x) } else { size.x };
                let h = if l.cross_justify { finite(avail.height(), size.y) } else { size.y };
                let band = if l.cross_justify { h } else { band_min.max(h).max(self.row_height) };
                let y = l.cross_align.align_size_within_range(h, Rangef::new(self.cursor.y, self.cursor.y + band)).min;
                let x = if l.main_dir == Direction::LeftToRight { self.cursor.x } else { self.cursor.x - w };
                Rect::from_min_size(pos2(x, y), vec2(w, h))
            }
        }
    }

    /// Moves the cursor past `rect`, which the caller has filled.
    pub fn advance_cursor_after_rect(&mut self, rect: Rect) {
        let spacing = self.style.spacing.item_spacing;
        self.min_rect = self.min_rect.union(rect);
        if let Some(g) = &mut self.grid {
            g.advance(rect);
            return;
        }
        match self.layout.main_dir {
            Direction::TopDown => self.cursor.y = rect.max.y + spacing.y,
            Direction::BottomUp => self.cursor.y = rect.min.y - spacing.y,
            Direction::LeftToRight => {
                self.cursor.x = rect.max.x + spacing.x;
                self.row_height = self.row_height.max(rect.max.y - self.cursor.y);
            }
            Direction::RightToLeft => {
                self.cursor.x = rect.min.x - spacing.x;
                self.row_height = self.row_height.max(rect.max.y - self.cursor.y);
            }
        }
    }

    pub fn allocate_space(&mut self, desired: Vec2) -> (Id, Rect) {
        let rect = self.place(desired);
        self.advance_cursor_after_rect(rect);
        (self.auto_id(), rect)
    }

    pub fn allocate_exact_size(&mut self, size: Vec2, sense: Sense) -> (Rect, Response) {
        let (id, rect) = self.allocate_space(size);
        let rect = Rect::from_min_size(rect.min, size.min(rect.size().max(size)));
        (rect, self.interact(rect, id, sense))
    }

    pub fn allocate_at_least(&mut self, size: Vec2, sense: Sense) -> (Rect, Response) {
        let (id, rect) = self.allocate_space(size);
        (rect, self.interact(rect, id, sense))
    }

    pub fn allocate_response(&mut self, size: Vec2, sense: Sense) -> Response {
        self.allocate_at_least(size, sense).1
    }

    pub fn allocate_rect(&mut self, rect: Rect, sense: Sense) -> Response {
        let id = self.auto_id();
        self.min_rect = self.min_rect.union(rect);
        self.interact(rect, id, sense)
    }

    pub fn allocate_painter(&mut self, size: Vec2, sense: Sense) -> (Response, Painter) {
        let (rect, response) = self.allocate_exact_size(size, sense);
        let painter = self.painter.with_clip_rect(rect);
        (response, painter)
    }

    /// After a panel took `used` out of this ui, continue in `remaining`.
    pub(crate) fn shrink_region(&mut self, remaining: Rect, used: Rect) {
        self.max_rect = remaining;
        self.cursor = start_of(&self.layout, remaining);
        self.row_height = 0.0;
        self.min_rect = self.min_rect.union(used);
    }

    pub fn add_space(&mut self, amount: f32) {
        let mut rect = Rect::from_pos(self.cursor);
        match self.layout.main_dir {
            Direction::TopDown => rect.max.y += amount,
            Direction::BottomUp => rect.min.y -= amount,
            Direction::LeftToRight => rect.max.x += amount,
            Direction::RightToLeft => rect.min.x -= amount,
        }
        let spacing = self.style.spacing.item_spacing;
        match self.layout.main_dir {
            Direction::TopDown => self.cursor.y += amount,
            Direction::BottomUp => self.cursor.y -= amount,
            Direction::LeftToRight => self.cursor.x += amount,
            Direction::RightToLeft => self.cursor.x -= amount,
        }
        let _ = spacing;
        self.min_rect = self.min_rect.union(rect);
    }

    pub fn interact(&self, rect: Rect, id: Id, sense: Sense) -> Response {
        self.ctx.interact(self.layer_id(), self.clip_rect(), rect, id, sense, self.enabled, self.menu.is_some())
    }

    pub fn interact_bg(&self, sense: Sense) -> Response {
        self.interact(self.min_rect, self.id.with("bg"), sense)
    }

    pub fn response(&self) -> Response {
        self.interact(self.min_rect, self.id, Sense::hover())
    }

    pub fn rect_contains_pointer(&self, rect: Rect) -> bool {
        self.ctx.pointer_hover_pos().is_some_and(|p| rect.contains(p) && self.clip_rect().contains(p))
    }

    pub fn ui_contains_pointer(&self) -> bool {
        self.rect_contains_pointer(self.min_rect)
    }

    pub fn end_row(&mut self) {
        let spacing = self.style.spacing.item_spacing;
        let band_min = self.style.spacing.interact_size.y;
        if let Some(g) = &mut self.grid {
            g.end_row(&self.painter, spacing.y);
            return;
        }
        if self.layout.is_horizontal() {
            self.cursor.x = start_of(&self.layout, self.max_rect).x;
            self.cursor.y += self.row_height.max(band_min) + spacing.y;
            self.row_height = 0.0;
        }
    }

    pub fn set_row_height(&mut self, height: f32) {
        self.row_height = height;
    }

    pub fn scroll_to_rect(&self, rect: Rect, _align: Option<Align>) {
        self.ctx.request_scroll_to(rect);
    }

    pub fn scroll_to_cursor(&self, _align: Option<Align>) {
        self.ctx.request_scroll_to(Rect::from_pos(self.cursor));
    }

    pub fn close_menu(&mut self) {
        self.ctx.close_menus();
    }

    // ---- nesting -----------------------------------------------------

    pub fn scope<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let layout = self.layout;
        self.with_layout_dyn(layout, Box::new(add_contents))
    }

    pub fn push_id<R>(&mut self, salt: impl Hash, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let id = self.id.with(salt);
        let layout = self.layout;
        let max = self.available_rect_before_wrap();
        let mut child = self.new_child(max, layout);
        child.id = id;
        if let Some(g) = &self.grid {
            child.grid = None;
            let _ = g;
        }
        let inner = add_contents(&mut child);
        self.finish_child(child, inner)
    }

    pub(crate) fn finish_child<R>(&mut self, child: Ui, inner: R) -> InnerResponse<R> {
        let rect = child.min_rect;
        self.advance_cursor_after_rect(rect);
        let response = self.interact(rect, child.id, Sense::hover());
        InnerResponse::new(inner, response)
    }

    fn with_layout_dyn<'c, R>(&mut self, layout: Layout, add_contents: Box<dyn FnOnce(&mut Ui) -> R + 'c>) -> InnerResponse<R> {
        let max = self.available_rect_before_wrap();
        let mut child = self.new_child(max, layout);
        let inner = add_contents(&mut child);
        self.finish_child(child, inner)
    }

    pub fn with_layout<R>(&mut self, layout: Layout, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout_dyn(layout, Box::new(add_contents))
    }

    pub fn horizontal<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::left_to_right(Align::Center), add_contents)
    }

    pub fn horizontal_top<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::left_to_right(Align::Min), add_contents)
    }

    pub fn horizontal_centered<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::left_to_right(Align::Center), add_contents)
    }

    pub fn horizontal_wrapped<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(true), add_contents)
    }

    pub fn vertical<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::top_down(Align::Min), add_contents)
    }

    pub fn vertical_centered<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::top_down(Align::Center), add_contents)
    }

    pub fn vertical_centered_justified<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::top_down_justified(Align::Center), add_contents)
    }

    pub fn centered_and_justified<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.with_layout(Layout::centered_and_justified(Direction::TopDown), add_contents)
    }

    pub fn allocate_ui<R>(&mut self, desired: Vec2, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let layout = self.layout;
        self.allocate_ui_with_layout(desired, layout, add_contents)
    }

    pub fn allocate_ui_with_layout<R>(&mut self, desired: Vec2, layout: Layout, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let avail = self.available_rect_before_wrap();
        let max = Rect::from_min_size(avail.min, desired.min(avail.size().max(desired)));
        let mut child = self.new_child(max, layout);
        let inner = add_contents(&mut child);
        self.finish_child(child, inner)
    }

    pub fn allocate_new_ui<R>(&mut self, max_rect: Rect, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.allocate_ui_at_rect(max_rect, add_contents)
    }

    pub fn allocate_ui_at_rect<R>(&mut self, max_rect: Rect, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let layout = self.layout;
        let mut child = self.new_child(max_rect, layout);
        let inner = add_contents(&mut child);
        let rect = child.min_rect;
        self.min_rect = self.min_rect.union(rect);
        let response = self.interact(rect, child.id, Sense::hover());
        InnerResponse::new(inner, response)
    }

    pub fn put(&mut self, rect: Rect, widget: impl Widget) -> Response {
        let layout = Layout::centered_and_justified(Direction::TopDown);
        let mut child = self.new_child(rect, layout);
        let response = widget.ui(&mut child);
        self.min_rect = self.min_rect.union(rect);
        response
    }

    pub fn add(&mut self, widget: impl Widget) -> Response {
        widget.ui(self)
    }

    pub fn add_sized(&mut self, size: impl Into<Vec2>, widget: impl Widget) -> Response {
        let size = size.into();
        let layout = Layout::centered_and_justified(self.layout.main_dir);
        self.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_min_size(size);
            ui.add(widget)
        })
        .inner
    }

    pub fn add_enabled(&mut self, enabled: bool, widget: impl Widget) -> Response {
        if enabled || !self.enabled {
            return widget.ui(self);
        }
        let was = (self.enabled, self.painter.opacity());
        self.set_enabled(false);
        let r = widget.ui(self);
        self.enabled = was.0;
        self.painter.set_opacity(was.1);
        r
    }

    pub fn add_enabled_ui<R>(&mut self, enabled: bool, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.scope(|ui| {
            ui.set_enabled(enabled);
            add_contents(ui)
        })
    }

    pub fn add_visible(&mut self, visible: bool, widget: impl Widget) -> Response {
        if visible {
            return widget.ui(self);
        }
        let was = self.painter.opacity();
        self.set_invisible();
        let r = widget.ui(self);
        self.painter.set_opacity(was);
        r
    }

    pub fn add_visible_ui<R>(&mut self, visible: bool, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.scope(|ui| {
            if !visible {
                ui.set_invisible();
            }
            add_contents(ui)
        })
    }

    pub fn indent<R>(&mut self, salt: impl Hash, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let indent = self.style.spacing.indent;
        let avail = self.available_rect_before_wrap();
        let max = avail.with_min_x(avail.min.x + indent);
        let mut child = self.new_child(max, Layout::top_down(Align::Min));
        child.id = self.id.with(salt);
        let inner = add_contents(&mut child);
        let mut rect = child.min_rect;
        rect.min.x = avail.min.x;
        self.finish_child_rect(rect, child.id, inner)
    }

    fn finish_child_rect<R>(&mut self, rect: Rect, id: Id, inner: R) -> InnerResponse<R> {
        self.advance_cursor_after_rect(rect);
        InnerResponse::new(inner, self.interact(rect, id, Sense::hover()))
    }

    pub fn group<R>(&mut self, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Frame::group(&self.style).show(self, add_contents)
    }

    pub fn collapsing<R>(&mut self, heading: impl Into<WidgetText>, add_contents: impl FnOnce(&mut Ui) -> R) -> CollapsingResponse<R> {
        CollapsingHeader::new(heading).show(self, add_contents)
    }

    pub fn columns<R>(&mut self, n: usize, add_contents: impl FnOnce(&mut [Ui]) -> R) -> R {
        let n = n.max(1);
        let spacing = self.style.spacing.item_spacing.x;
        let avail = self.available_rect_before_wrap();
        let width = (avail.width() - spacing * (n - 1) as f32) / n as f32;
        let mut cols: Vec<Ui> = (0..n)
            .map(|i| {
                let x = avail.min.x + i as f32 * (width + spacing);
                let max = Rect::from_min_max(pos2(x, avail.min.y), pos2(x + width, avail.max.y));
                let mut c = self.new_child(max, Layout::top_down(Align::Min));
                c.id = self.id.with(("column", i));
                c
            })
            .collect();
        let inner = add_contents(&mut cols);
        let rect = cols.iter().fold(Rect::from_pos(avail.min), |r, c| r.union(c.min_rect));
        let rect = rect.with_max_x(avail.min.x + width * n as f32 + spacing * (n - 1) as f32);
        self.advance_cursor_after_rect(rect);
        inner
    }

    pub fn menu_button<R>(&mut self, title: impl Into<WidgetText>, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        menu::menu_button(self, title, add_contents)
    }

    // ---- widgets -----------------------------------------------------

    pub fn label(&mut self, text: impl Into<WidgetText>) -> Response {
        Label::new(text).ui(self)
    }

    pub fn colored_label(&mut self, color: impl Into<crate::Color32>, text: impl Into<RichText>) -> Response {
        Label::new(text.into().color(color)).ui(self)
    }

    pub fn heading(&mut self, text: impl Into<RichText>) -> Response {
        Label::new(text.into().heading()).ui(self)
    }

    pub fn monospace(&mut self, text: impl Into<RichText>) -> Response {
        Label::new(text.into().monospace()).ui(self)
    }

    pub fn code(&mut self, text: impl Into<RichText>) -> Response {
        Label::new(text.into().code()).ui(self)
    }

    pub fn small(&mut self, text: impl Into<RichText>) -> Response {
        Label::new(text.into().small()).ui(self)
    }

    pub fn strong(&mut self, text: impl Into<RichText>) -> Response {
        Label::new(text.into().strong()).ui(self)
    }

    pub fn weak(&mut self, text: impl Into<RichText>) -> Response {
        Label::new(text.into().weak()).ui(self)
    }

    pub fn link(&mut self, text: impl Into<WidgetText>) -> Response {
        Link::new(text).ui(self)
    }

    pub fn hyperlink(&mut self, url: impl ToString) -> Response {
        Hyperlink::new(url).ui(self)
    }

    pub fn hyperlink_to(&mut self, label: impl Into<WidgetText>, url: impl ToString) -> Response {
        Hyperlink::from_label_and_url(label, url).ui(self)
    }

    pub fn button(&mut self, text: impl Into<WidgetText>) -> Response {
        Button::new(text).ui(self)
    }

    pub fn small_button(&mut self, text: impl Into<WidgetText>) -> Response {
        Button::new(text).small().ui(self)
    }

    pub fn checkbox(&mut self, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
        Checkbox::new(checked, text).ui(self)
    }

    pub fn toggle_value(&mut self, selected: &mut bool, text: impl Into<WidgetText>) -> Response {
        let mut r = SelectableLabel::new(*selected, text).ui(self);
        if r.clicked() {
            *selected = !*selected;
            r.mark_changed();
        }
        r
    }

    pub fn radio(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response {
        RadioButton::new(selected, text).ui(self)
    }

    pub fn radio_value<V: PartialEq>(&mut self, current: &mut V, alternative: V, text: impl Into<WidgetText>) -> Response {
        let mut r = self.radio(*current == alternative, text);
        if r.clicked() && *current != alternative {
            *current = alternative;
            r.mark_changed();
        }
        r
    }

    pub fn selectable_label(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response {
        SelectableLabel::new(selected, text).ui(self)
    }

    pub fn selectable_value<V: PartialEq>(&mut self, current: &mut V, selected: V, text: impl Into<WidgetText>) -> Response {
        let mut r = self.selectable_label(*current == selected, text);
        if r.clicked() && *current != selected {
            *current = selected;
            r.mark_changed();
        }
        r
    }

    pub fn text_edit_singleline(&mut self, text: &mut String) -> Response {
        TextEdit::singleline(text).ui(self)
    }

    pub fn text_edit_multiline(&mut self, text: &mut String) -> Response {
        TextEdit::multiline(text).ui(self)
    }

    pub fn code_editor(&mut self, text: &mut String) -> Response {
        TextEdit::multiline(text).code_editor().ui(self)
    }

    pub fn add_slider<N: Numeric>(&mut self, value: &mut N, range: RangeInclusive<N>) -> Response {
        Slider::new(value, range).ui(self)
    }

    pub fn drag_value<N: Numeric>(&mut self, value: &mut N) -> Response {
        DragValue::new(value).ui(self)
    }

    pub fn separator(&mut self) -> Response {
        Separator::default().ui(self)
    }

    pub fn spinner(&mut self) -> Response {
        Spinner::new().ui(self)
    }

    pub fn image(&mut self, source: impl Into<ImageSource>) -> Response {
        Image::new(source).ui(self)
    }

    /// A symbol from the KosixOS icon set, sized like the body text.
    pub fn icon(&mut self, icon: Icon) -> Response {
        IconWidget::new(icon).ui(self)
    }

    /// A small square button with a system icon.
    pub fn icon_button(&mut self, icon: Icon) -> Response {
        Button::icon(icon).ui(self)
    }

    pub fn color_edit_button_srgba(&mut self, color: &mut crate::Color32) -> Response {
        crate::widgets::color_picker::color_edit_button_srgba(self, color)
    }

    pub fn color_edit_button_srgb(&mut self, rgb: &mut [u8; 3]) -> Response {
        let mut c = crate::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let r = self.color_edit_button_srgba(&mut c);
        *rgb = [c.r(), c.g(), c.b()];
        r
    }

    pub fn text_style_height(&self, style: &TextStyle) -> f32 {
        crate::text::row_height(self.style.font_id(*style))
    }

    pub fn texture_id_size(&self, texture: TextureId) -> Option<Vec2> {
        self.ctx.texture(texture).map(|t| vec2(t.width as f32, t.height as f32))
    }
}

use crate::emath::Rangef;
