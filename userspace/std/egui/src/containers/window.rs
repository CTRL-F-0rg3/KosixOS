use crate::containers::{Area, Frame, ScrollArea};
use crate::context::{Context, CursorIcon};
use crate::emath::{Align, Align2, Pos2, Rect, Vec2, pos2, vec2};
use crate::id::{Id, Order};
use crate::layout::Layout;
use crate::response::{InnerResponse, Sense};
use crate::shape::{Icon, triangle};
use crate::style::{Stroke, TextStyle};
use crate::text::WidgetText;
use crate::ui::Ui;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct WindowState {
    size: Vec2,
    collapsed: bool,
}

/// A floating, movable panel with a title bar.
pub struct Window<'open> {
    title: WidgetText,
    id: Option<Id>,
    open: Option<&'open mut bool>,
    area: Area,
    frame: Option<Frame>,
    resizable: Option<bool>,
    collapsible: bool,
    title_bar: bool,
    default_size: Option<Vec2>,
    min_size: Vec2,
    max_size: Vec2,
    fixed_size: Option<Vec2>,
    scroll: [bool; 2],
    default_open: bool,
    centered: bool,
}

impl<'open> Window<'open> {
    pub fn new(title: impl Into<WidgetText>) -> Window<'open> {
        let title = title.into();
        let id = Id::new(title.text());
        Window {
            title,
            id: None,
            open: None,
            area: Area::new(id),
            frame: None,
            resizable: None,
            collapsible: true,
            title_bar: true,
            default_size: None,
            min_size: vec2(120.0, 40.0),
            max_size: Vec2::INFINITY,
            fixed_size: None,
            scroll: [false, false],
            default_open: true,
            centered: false,
        }
    }

    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self.area = self.area.id(id);
        self
    }

    pub fn open(mut self, open: &'open mut bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn enabled(mut self, v: bool) -> Self {
        self.area = self.area.enabled(v);
        self
    }

    pub fn movable(mut self, v: bool) -> Self {
        self.area = self.area.movable(v);
        self
    }

    pub fn interactable(mut self, v: bool) -> Self {
        self.area = self.area.interactable(v);
        self
    }

    pub fn order(mut self, order: Order) -> Self {
        self.area = self.area.order(order);
        self
    }

    pub fn default_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.area = self.area.default_pos(p);
        self
    }

    pub fn current_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.area = self.area.current_pos(p);
        self
    }

    pub fn fixed_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.area = self.area.fixed_pos(p);
        self
    }

    pub fn anchor(mut self, align: Align2, offset: impl Into<Vec2>) -> Self {
        self.area = self.area.anchor(align, offset);
        self
    }

    pub fn pivot(mut self, pivot: Align2) -> Self {
        self.area = self.area.pivot(pivot);
        self
    }

    pub fn constrain(mut self, v: bool) -> Self {
        self.area = self.area.constrain(v);
        self
    }

    /// KosixOS: opens centred on the screen.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    pub fn frame(mut self, frame: Frame) -> Self {
        self.frame = Some(frame);
        self
    }

    pub fn resizable(mut self, v: impl Into<crate::Vec2b>) -> Self {
        self.resizable = Some(v.into().any());
        self
    }

    pub fn collapsible(mut self, v: bool) -> Self {
        self.collapsible = v;
        self
    }

    pub fn title_bar(mut self, v: bool) -> Self {
        self.title_bar = v;
        self
    }

    pub fn default_open(mut self, v: bool) -> Self {
        self.default_open = v;
        self
    }

    pub fn default_size(mut self, s: impl Into<Vec2>) -> Self {
        self.default_size = Some(s.into());
        self
    }

    pub fn default_width(mut self, w: f32) -> Self {
        let h = self.default_size.map_or(0.0, |s| s.y);
        self.default_size = Some(vec2(w, h));
        self
    }

    pub fn default_height(mut self, h: f32) -> Self {
        let w = self.default_size.map_or(0.0, |s| s.x);
        self.default_size = Some(vec2(w, h));
        self
    }

    pub fn min_width(mut self, w: f32) -> Self {
        self.min_size.x = w;
        self
    }

    pub fn min_height(mut self, h: f32) -> Self {
        self.min_size.y = h;
        self
    }

    pub fn min_size(mut self, s: impl Into<Vec2>) -> Self {
        self.min_size = s.into();
        self
    }

    pub fn max_width(mut self, w: f32) -> Self {
        self.max_size.x = w;
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_size.y = h;
        self
    }

    pub fn max_size(mut self, s: impl Into<Vec2>) -> Self {
        self.max_size = s.into();
        self
    }

    pub fn fixed_size(mut self, s: impl Into<Vec2>) -> Self {
        self.fixed_size = Some(s.into());
        self.resizable = Some(false);
        self
    }

    pub fn auto_sized(mut self) -> Self {
        self.resizable = Some(false);
        self.scroll = [false, false];
        self
    }

    pub fn vscroll(mut self, v: bool) -> Self {
        self.scroll[1] = v;
        self
    }

    pub fn hscroll(mut self, v: bool) -> Self {
        self.scroll[0] = v;
        self
    }

    pub fn scroll(mut self, v: impl Into<crate::Vec2b>) -> Self {
        let v = v.into();
        self.scroll = [v.x, v.y];
        self
    }

    pub fn scroll2(self, v: impl Into<crate::Vec2b>) -> Self {
        self.scroll(v)
    }

    pub fn show<R>(self, ctx: &Context, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>> {
        if self.open.as_deref() == Some(&false) {
            return None;
        }
        let style = ctx.style();
        let id = self.id.unwrap_or_else(|| Id::new(self.title.text()));
        let state_id = id.with("window");
        let resizable = self.resizable.unwrap_or(self.scroll[0] || self.scroll[1] || self.default_size.is_some_and(|s| s.y > 0.0));
        let mut state: WindowState = ctx.data(|d| d.get_temp(state_id)).unwrap_or(WindowState { size: Vec2::ZERO, collapsed: !self.default_open });
        let frame = self.frame.unwrap_or_else(|| Frame::window(&style));
        let screen = ctx.screen_rect();
        let mut area = self.area;
        if self.centered && !area.is_open(ctx) {
            area = area.default_pos(screen.center()).pivot(Align2::CENTER_CENTER);
        } else if !area.is_open(ctx) && self.default_size.is_some() {
            let s = self.default_size.unwrap_or_default();
            area = area.default_pos(pos2((screen.center().x - s.x * 0.5).max(screen.min.x + 16.0), (screen.center().y - s.y.max(200.0) * 0.5).max(screen.min.y + 16.0)));
        }
        let content_w = self.fixed_size.map(|s| s.x).or_else(|| (state.size.x > 0.0 && resizable).then_some(state.size.x)).or(self.default_size.map(|s| s.x).filter(|w| *w > 0.0));
        let content_h = self.fixed_size.map(|s| s.y).or_else(|| (state.size.y > 0.0 && resizable).then_some(state.size.y)).or(self.default_size.map(|s| s.y).filter(|h| *h > 0.0));
        let title = self.title.clone();
        let mut open_flag = true;
        let mut inner_value = None;
        let title_h = style.spacing.interact_size.y + 6.0;
        let m = frame.inner_margin;
        let (collapsible, title_bar, has_close, scroll, min_size, max_size) = (self.collapsible, self.title_bar, self.open.is_some(), self.scroll, self.min_size, self.max_size);
        let mut resize_delta = Vec2::ZERO;
        let mut move_delta = Vec2::ZERO;
        let area_id = area.layer().id;
        let response = area.show(ctx, |ui| {
            let start = ui.max_rect().min;
            let bg = ui.painter().add(crate::shape::Shape::Noop);
            let mut y = start.y;
            if title_bar {
                y += title_h;
            }
            if !state.collapsed {
                let max_w = content_w.unwrap_or(max_size.x.min(screen.width() * 0.8).min(560.0));
                let max = Rect::from_min_size(pos2(start.x + m.left, y + m.top), vec2(max_w, content_h.unwrap_or(screen.max.y - y - m.top - m.bottom).max(0.0)));
                let mut child = ui.new_child(max, Layout::top_down(Align::Min));
                if let Some(w) = content_w {
                    child.set_min_width(w);
                }
                if let Some(h) = content_h {
                    child.set_min_height(h);
                    child.set_max_height(h);
                }
                child.set_clip_rect(max.intersect(screen).with_max_x(if content_w.is_some() { max.max.x } else { screen.max.x }));
                let r = if scroll[0] || scroll[1] {
                    ScrollArea::new([scroll[0], scroll[1]]).auto_shrink([!resizable, !resizable]).show(&mut child, add_contents).inner
                } else {
                    add_contents(&mut child)
                };
                inner_value = Some(r);
                let used = child.min_rect();
                let w = used.width().max(min_size.x - m.left - m.right);
                let h = if content_h.is_some() { max.height() } else { used.height() };
                state.size = vec2(content_w.unwrap_or(w).max(w.min(content_w.unwrap_or(w))), h);
                if !resizable {
                    state.size = vec2(w, used.height());
                }
                ui.expand_to_include_rect(Rect::from_min_size(pos2(start.x, y), vec2(state.size.x + m.left + m.right, state.size.y + m.top + m.bottom)));
            }
            let width = (state.size.x + m.left + m.right).max(min_size.x);
            let full = Rect::from_min_max(start, pos2(start.x + width, ui.min_rect().max.y.max(start.y + title_h)));
            ui.expand_to_include_rect(full);
            ui.painter().set(bg, frame.paint(full));
            if title_bar {
                let title_rect = Rect::from_min_size(start, vec2(width, title_h));
                let p = ui.painter().clone();
                let v = &style.visuals;
                let mut x = title_rect.min.x + m.left;
                if collapsible {
                    let r = Rect::from_center_size(pos2(x + 8.0, title_rect.center().y), Vec2::splat(18.0));
                    let resp = ui.interact(r, id.with("collapse"), Sense::click());
                    if resp.clicked() {
                        state.collapsed = !state.collapsed;
                    }
                    let open = ui.ctx().animate_bool(id.with("collapse_anim"), !state.collapsed);
                    let color = if resp.hovered() { v.strong_text_color() } else { v.text_color() };
                    p.add(crate::shape::Shape::convex_polygon(triangle(r.center(), 9.0, open * std::f32::consts::FRAC_PI_2), color, Stroke::NONE));
                    x += 22.0;
                }
                let g = title.clone().map_rich(|t| t.strong()).into_galley(&style, None, TextStyle::Body, v.text_color());
                p.galley(pos2(x, title_rect.center().y - g.size().y * 0.5).round(), g, v.text_color());
                if has_close {
                    let r = Rect::from_center_size(pos2(title_rect.max.x - m.right - 10.0, title_rect.center().y), Vec2::splat(24.0));
                    let resp = ui.interact(r, id.with("close"), Sense::click());
                    if resp.hovered() {
                        p.circle_filled(r.center(), 12.0, v.error_fg_color.gamma_multiply(0.85));
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    p.icon(Icon::Close, r.shrink(6.0), if resp.hovered() { crate::Color32::WHITE } else { v.text_color() });
                    if resp.clicked() {
                        open_flag = false;
                    }
                }
                if !state.collapsed {
                    p.hline(full.min.x + 1.0..=full.max.x - 1.0, title_rect.max.y, Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color));
                }
                let drag = ui.interact(title_rect, id.with("title"), Sense::click_and_drag());
                if drag.double_clicked() && collapsible {
                    state.collapsed = !state.collapsed;
                }
                if drag.dragged() {
                    move_delta = drag.drag_delta();
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
            }
            if resizable && !state.collapsed {
                let grip = Rect::from_min_max(full.max - Vec2::splat(14.0), full.max);
                let r = ui.interact(grip, id.with("resize"), Sense::drag());
                if r.hovered() || r.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
                }
                if r.dragged() {
                    resize_delta = r.drag_delta();
                }
                let c = style.visuals.weak_text_color();
                for i in 1..3 {
                    let d = i as f32 * 4.0;
                    ui.painter().line_segment([pos2(full.max.x - 3.0 - d, full.max.y - 3.0), pos2(full.max.x - 3.0, full.max.y - 3.0 - d)], Stroke::new(1.0, c));
                }
            }
        });
        if move_delta != Vec2::ZERO {
            ctx.memory_mut(|m| {
                if let Some(a) = m.areas.get_mut(&area_id) {
                    a.pivot_pos += move_delta;
                }
            });
            ctx.request_repaint();
        }
        if resize_delta != Vec2::ZERO {
            let base = vec2(content_w.unwrap_or(state.size.x), content_h.unwrap_or(state.size.y));
            state.size = (base + resize_delta).max(min_size).min(max_size);
            ctx.request_repaint();
        } else if resizable && content_h.is_none() && !state.collapsed {
            state.size.y = state.size.y.max(min_size.y);
        }
        ctx.data_mut(|d| d.insert_temp(state_id, state));
        if !open_flag && let Some(o) = self.open {
            *o = false;
        }
        Some(InnerResponse::new(inner_value, response.response))
    }
}
