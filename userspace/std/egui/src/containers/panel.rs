use std::ops::RangeInclusive;

use crate::containers::Frame;
use crate::context::{Context, CursorIcon};
use crate::emath::{Rect, pos2};
use crate::id::{Id, LayerId};
use crate::response::{InnerResponse, Sense};
use crate::shape::Shape;
use crate::style::Stroke;
use crate::ui::Ui;

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn horizontal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

struct Panel {
    side: Side,
    id: Id,
    frame: Option<Frame>,
    resizable: bool,
    separator: bool,
    default: Option<f32>,
    range: RangeInclusive<f32>,
}

impl Panel {
    fn new(side: Side, id: Id) -> Panel {
        Panel { side, id, frame: None, resizable: side.horizontal(), separator: true, default: None, range: 0.0..=f32::INFINITY }
    }

    /// Lays out the panel inside `region`; returns the inner value and the rect it took.
    fn show_in<R>(self, ctx: &Context, layer: LayerId, region: Rect, add_contents: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
        let style = ctx.style();
        let frame = self.frame.unwrap_or_else(|| Frame::side_top_panel(&style));
        let stored: Option<f32> = ctx.data(|d| d.get_temp(self.id));
        let horizontal = self.side.horizontal();
        let fixed = (*self.range.start() == *self.range.end()).then_some(*self.range.start());
        let measured_id = self.id.with("measured");
        let measured: Option<f32> = if horizontal || self.resizable { None } else { ctx.data(|d| d.get_temp(measured_id)) };
        let fallback = (!horizontal).then(|| style.spacing.interact_size.y + frame.total_margin().sum().y);
        let size = fixed.or(stored).or(self.default).or(measured).or(fallback).map(|s| s.clamp(*self.range.start(), *self.range.end()));
        let auto_height = !horizontal && fixed.is_none() && stored.is_none() && self.default.is_none();
        let mut rect = region;
        match (self.side, size) {
            (Side::Left, Some(w)) => rect.max.x = rect.min.x + w,
            (Side::Right, Some(w)) => rect.min.x = rect.max.x - w,
            (Side::Top, Some(h)) => rect.max.y = rect.min.y + h,
            (Side::Bottom, Some(h)) => rect.min.y = rect.max.y - h,
            (Side::Left | Side::Right, None) => {
                let w = 200.0f32.clamp(*self.range.start(), *self.range.end());
                if self.side == Side::Left { rect.max.x = rect.min.x + w } else { rect.min.x = rect.max.x - w }
            }
            _ => {}
        }
        let painter_bg = ctx.layer_painter(layer).with_clip_rect(rect);
        let bg = painter_bg.add(Shape::Noop);
        let m = frame.total_margin();
        let inner_max = Rect::from_min_max(rect.min + m.left_top(), rect.max - m.right_bottom());
        let mut ui = Ui::new(ctx.clone(), layer, self.id, inner_max, rect);
        if horizontal {
            ui.set_min_height(inner_max.height());
        } else {
            ui.set_min_width(inner_max.width());
        }
        let inner = add_contents(&mut ui);
        let content = ui.min_rect();
        if auto_height {
            let h = (content.height() + m.top + m.bottom).clamp(*self.range.start(), *self.range.end());
            if measured != Some(h) && !self.resizable {
                ctx.data_mut(|d| d.insert_temp(measured_id, h));
                ctx.request_repaint();
            }
            if self.side == Side::Top { rect.max.y = rect.min.y + h } else { rect.min.y = rect.max.y - h }
        }
        painter_bg.with_clip_rect(rect).set(bg, frame.paint(rect));
        let line = Stroke::new(1.0, style.visuals.widgets.noninteractive.bg_stroke.color);
        let edge = match self.side {
            Side::Left => rect.max.x,
            Side::Right => rect.min.x,
            Side::Top => rect.max.y,
            Side::Bottom => rect.min.y,
        };
        if self.resizable {
            let grip = if horizontal { Rect::from_min_max(pos2(edge - 3.0, rect.min.y), pos2(edge + 3.0, rect.max.y)) } else { Rect::from_min_max(pos2(rect.min.x, edge - 3.0), pos2(rect.max.x, edge + 3.0)) };
            let r = ctx.interact(layer, ctx.screen_rect(), grip, self.id.with("resize"), Sense::drag(), true, false);
            if r.hovered() || r.dragged() {
                ctx.set_cursor_icon(if horizontal { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
            }
            if r.dragged() {
                let d = r.drag_delta();
                let cur = if horizontal { rect.width() } else { rect.height() };
                let delta = match self.side {
                    Side::Left => d.x,
                    Side::Right => -d.x,
                    Side::Top => d.y,
                    Side::Bottom => -d.y,
                };
                let next = (cur + delta).clamp(self.range.start().max(40.0), self.range.end().max(40.0));
                ctx.data_mut(|data| data.insert_temp(self.id, next));
            }
            if self.separator || r.hovered() || r.dragged() {
                let stroke = if r.hovered() || r.dragged() { Stroke::new(2.0, style.visuals.accent) } else { line };
                draw_edge(ctx, layer, self.side, rect, edge, stroke);
            }
        } else if self.separator {
            draw_edge(ctx, layer, self.side, rect, edge, line);
        }
        ctx.register_area(layer, rect);
        (inner, rect)
    }
}

fn draw_edge(ctx: &Context, layer: LayerId, side: Side, rect: Rect, edge: f32, stroke: Stroke) {
    let p = ctx.layer_painter(layer);
    let e = if matches!(side, Side::Left | Side::Top) { edge - 0.5 } else { edge + 0.5 };
    if side.horizontal() {
        p.vline(e, rect.min.y..=rect.max.y, stroke);
    } else {
        p.hline(rect.min.x..=rect.max.x, e, stroke);
    }
}

fn remaining(region: Rect, used: Rect, side: Side) -> Rect {
    match side {
        Side::Left => region.with_min_x(used.max.x),
        Side::Right => region.with_max_x(used.min.x),
        Side::Top => region.with_min_y(used.max.y),
        Side::Bottom => region.with_max_y(used.min.y),
    }
}

macro_rules! panel_builder {
    ($t:ident) => {
        impl $t {
            pub fn frame(mut self, frame: Frame) -> Self {
                self.0.frame = Some(frame);
                self
            }

            pub fn resizable(mut self, v: bool) -> Self {
                self.0.resizable = v;
                self
            }

            pub fn show_separator_line(mut self, v: bool) -> Self {
                self.0.separator = v;
                self
            }

            pub fn show<R>(self, ctx: &Context, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
                let region = ctx.available_rect();
                let side = self.0.side;
                let id = self.0.id;
                let (inner, rect) = self.0.show_in(ctx, LayerId::background(), region, add_contents);
                ctx.set_available_rect(remaining(region, rect, side));
                ctx.expand_used_rect(rect);
                let response = ctx.interact(LayerId::background(), rect, rect, id, Sense::hover(), true, false);
                InnerResponse::new(inner, response)
            }

            pub fn show_inside<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
                let region = ui.available_rect_before_wrap();
                let side = self.0.side;
                let id = self.0.id;
                let ctx = ui.ctx().clone();
                let (inner, rect) = self.0.show_in(&ctx, ui.layer_id(), region, add_contents);
                ui.shrink_region(remaining(region, rect, side), rect);
                let response = ui.interact(rect, id, Sense::hover());
                InnerResponse::new(inner, response)
            }
        }
    };
}

pub struct SidePanel(Panel);
pub struct TopBottomPanel(Panel);

impl SidePanel {
    pub fn left(id: impl std::hash::Hash) -> SidePanel {
        SidePanel(Panel::new(Side::Left, Id::new(id)))
    }

    pub fn right(id: impl std::hash::Hash) -> SidePanel {
        SidePanel(Panel::new(Side::Right, Id::new(id)))
    }

    pub fn default_width(mut self, w: f32) -> Self {
        self.0.default = Some(w);
        self
    }

    pub fn min_width(mut self, w: f32) -> Self {
        self.0.range = w..=*self.0.range.end();
        self
    }

    pub fn max_width(mut self, w: f32) -> Self {
        self.0.range = *self.0.range.start()..=w;
        self
    }

    pub fn width_range(mut self, r: impl Into<crate::emath::Rangef>) -> Self {
        let r = r.into();
        self.0.range = r.min..=r.max;
        self
    }

    pub fn exact_width(mut self, w: f32) -> Self {
        self.0.range = w..=w;
        self
    }
}

impl TopBottomPanel {
    pub fn top(id: impl std::hash::Hash) -> TopBottomPanel {
        TopBottomPanel(Panel::new(Side::Top, Id::new(id)))
    }

    pub fn bottom(id: impl std::hash::Hash) -> TopBottomPanel {
        TopBottomPanel(Panel::new(Side::Bottom, Id::new(id)))
    }

    pub fn default_height(mut self, h: f32) -> Self {
        self.0.default = Some(h);
        self
    }

    pub fn min_height(mut self, h: f32) -> Self {
        self.0.range = h..=*self.0.range.end();
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.0.range = *self.0.range.start()..=h;
        self
    }

    pub fn height_range(mut self, r: impl Into<crate::emath::Rangef>) -> Self {
        let r = r.into();
        self.0.range = r.min..=r.max;
        self
    }

    pub fn exact_height(mut self, h: f32) -> Self {
        self.0.range = h..=h;
        self
    }
}

panel_builder!(SidePanel);
panel_builder!(TopBottomPanel);

/// Fills whatever the side and top/bottom panels left over.
#[derive(Default)]
pub struct CentralPanel {
    frame: Option<Frame>,
}

impl CentralPanel {
    pub fn frame(mut self, frame: Frame) -> Self {
        self.frame = Some(frame);
        self
    }

    fn show_in<R>(self, ctx: &Context, layer: LayerId, rect: Rect, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let frame = self.frame.unwrap_or_else(|| Frame::central_panel(&ctx.style()));
        let painter = ctx.layer_painter(layer).with_clip_rect(rect);
        painter.add(frame.paint(rect));
        let m = frame.total_margin();
        let inner_max = Rect::from_min_max(rect.min + m.left_top(), rect.max - m.right_bottom());
        let id = Id::new("central_panel");
        let mut ui = Ui::new(ctx.clone(), layer, id, inner_max, rect);
        let inner = add_contents(&mut ui);
        ctx.register_area(layer, rect);
        let response = ctx.interact(layer, rect, rect, id, Sense::hover(), true, false);
        InnerResponse::new(inner, response)
    }

    pub fn show<R>(self, ctx: &Context, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let rect = ctx.available_rect();
        let r = self.show_in(ctx, LayerId::background(), rect, add_contents);
        ctx.set_available_rect(Rect::from_min_max(rect.min, rect.min));
        ctx.expand_used_rect(rect);
        r
    }

    pub fn show_inside<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let rect = ui.available_rect_before_wrap();
        let ctx = ui.ctx().clone();
        let r = self.show_in(&ctx, ui.layer_id(), rect, add_contents);
        ui.advance_cursor_after_rect(rect);
        r
    }
}
