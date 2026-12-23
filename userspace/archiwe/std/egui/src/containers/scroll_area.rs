use std::ops::Range;

use crate::context::CursorIcon;
use crate::emath::{Rect, Vec2, pos2, vec2};
use crate::id::Id;
use crate::response::Sense;
use crate::ui::Ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vec2b {
    pub x: bool,
    pub y: bool,
}

impl Vec2b {
    pub const FALSE: Vec2b = Vec2b { x: false, y: false };
    pub const TRUE: Vec2b = Vec2b { x: true, y: true };

    pub fn new(x: bool, y: bool) -> Vec2b {
        Vec2b { x, y }
    }

    pub fn any(&self) -> bool {
        self.x || self.y
    }
}

impl From<bool> for Vec2b {
    fn from(v: bool) -> Vec2b {
        Vec2b { x: v, y: v }
    }
}

impl From<[bool; 2]> for Vec2b {
    fn from(v: [bool; 2]) -> Vec2b {
        Vec2b { x: v[0], y: v[1] }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBarVisibility {
    AlwaysHidden,
    #[default]
    VisibleWhenNeeded,
    AlwaysVisible,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub offset: Vec2,
    content: Vec2,
    viewport: Vec2,
    known: bool,
}

pub struct ScrollAreaOutput<R> {
    pub inner: R,
    pub id: Id,
    pub state: State,
    pub content_size: Vec2,
    pub inner_rect: Rect,
}

#[derive(Clone, Debug)]
pub struct ScrollArea {
    dirs: [bool; 2],
    max_size: Vec2,
    min_scrolled: Vec2,
    auto_shrink: Vec2b,
    id_salt: Option<Id>,
    stick_to_bottom: bool,
    stick_to_right: bool,
    offset: [Option<f32>; 2],
    visibility: ScrollBarVisibility,
    enabled: bool,
    drag: bool,
}

impl ScrollArea {
    pub fn new(dirs: impl Into<Vec2b>) -> ScrollArea {
        let d = dirs.into();
        ScrollArea {
            dirs: [d.x, d.y],
            max_size: Vec2::INFINITY,
            min_scrolled: vec2(64.0, 64.0),
            auto_shrink: Vec2b::TRUE,
            id_salt: None,
            stick_to_bottom: false,
            stick_to_right: false,
            offset: [None, None],
            visibility: ScrollBarVisibility::default(),
            enabled: true,
            drag: false,
        }
    }

    pub fn vertical() -> ScrollArea {
        ScrollArea::new([false, true])
    }

    pub fn horizontal() -> ScrollArea {
        ScrollArea::new([true, false])
    }

    pub fn both() -> ScrollArea {
        ScrollArea::new([true, true])
    }

    pub fn neither() -> ScrollArea {
        ScrollArea::new([false, false])
    }

    pub fn max_width(mut self, w: f32) -> Self {
        self.max_size.x = w;
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_size.y = h;
        self
    }

    pub fn min_scrolled_width(mut self, w: f32) -> Self {
        self.min_scrolled.x = w;
        self
    }

    pub fn min_scrolled_height(mut self, h: f32) -> Self {
        self.min_scrolled.y = h;
        self
    }

    pub fn auto_shrink(mut self, v: impl Into<Vec2b>) -> Self {
        self.auto_shrink = v.into();
        self
    }

    pub fn id_source(self, salt: impl std::hash::Hash) -> Self {
        self.id_salt(salt)
    }

    pub fn id_salt(mut self, salt: impl std::hash::Hash) -> Self {
        self.id_salt = Some(Id::new(salt));
        self
    }

    pub fn stick_to_bottom(mut self, v: bool) -> Self {
        self.stick_to_bottom = v;
        self
    }

    pub fn stick_to_right(mut self, v: bool) -> Self {
        self.stick_to_right = v;
        self
    }

    pub fn vertical_scroll_offset(mut self, y: f32) -> Self {
        self.offset[1] = Some(y);
        self
    }

    pub fn horizontal_scroll_offset(mut self, x: f32) -> Self {
        self.offset[0] = Some(x);
        self
    }

    pub fn scroll_offset(mut self, v: Vec2) -> Self {
        self.offset = [Some(v.x), Some(v.y)];
        self
    }

    pub fn scroll_bar_visibility(mut self, v: ScrollBarVisibility) -> Self {
        self.visibility = v;
        self
    }

    pub fn enable_scrolling(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }

    pub fn drag_to_scroll(mut self, v: bool) -> Self {
        self.drag = v;
        self
    }

    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
        self.show_viewport(ui, |ui, _| add_contents(ui))
    }

    pub fn show_rows<R>(self, ui: &mut Ui, row_height: f32, total_rows: usize, add_contents: impl FnOnce(&mut Ui, Range<usize>) -> R) -> ScrollAreaOutput<R> {
        let spacing = ui.spacing().item_spacing.y;
        let step = row_height + spacing;
        self.show_viewport(ui, |ui, viewport| {
            ui.set_min_height((step * total_rows as f32 - spacing).max(0.0));
            let first = ((viewport.min.y / step).floor().max(0.0) as usize).min(total_rows);
            let last = (((viewport.max.y / step).ceil() as usize) + 1).min(total_rows);
            ui.add_space(first as f32 * step);
            add_contents(ui, first..last)
        })
    }

    pub fn show_viewport<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui, Rect) -> R) -> ScrollAreaOutput<R> {
        let id = match self.id_salt {
            Some(salt) => ui.id().with(salt),
            None => ui.next_auto_id().with("scroll_area"),
        };
        let ctx = ui.ctx().clone();
        let mut state: State = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        let avail = ui.available_rect_before_wrap();
        let s = ui.style().clone();
        let bar = s.spacing.scroll.bar_width + s.spacing.scroll.bar_outer_margin;

        let fin = |v: f32, f: f32| if v.is_finite() { v } else { f };
        let mut size = vec2(fin(avail.width(), state.content.x).min(self.max_size.x), fin(avail.height(), state.content.y).min(self.max_size.y));
        if self.auto_shrink.x && state.known && !self.dirs[0] {
            size.x = size.x.min(state.content.x + if self.dirs[1] && state.content.y > state.viewport.y { bar } else { 0.0 });
        }
        if self.auto_shrink.y && state.known {
            size.y = size.y.min(state.content.y);
        }
        if self.dirs[0] && !self.auto_shrink.x {
            size.x = size.x.max(self.min_scrolled.x.min(fin(avail.width(), size.x)));
        }
        if self.dirs[1] && !self.auto_shrink.y {
            size.y = size.y.max(self.min_scrolled.y.min(fin(avail.height(), size.y)));
        }
        let outer = Rect::from_min_size(avail.min, size.max(Vec2::ZERO));
        let need_v = self.dirs[1] && state.content.y > outer.height() + 0.5 && self.visibility != ScrollBarVisibility::AlwaysHidden;
        let need_h = self.dirs[0] && state.content.x > outer.width() + 0.5 && self.visibility != ScrollBarVisibility::AlwaysHidden;
        let inner = Rect::from_min_max(outer.min, pos2(outer.max.x - if need_v { bar } else { 0.0 }, outer.max.y - if need_h { bar } else { 0.0 }));

        let max_offset = |content: Vec2| (content - inner.size()).max(Vec2::ZERO);
        let was_at_bottom = state.known && state.offset.y >= max_offset(state.content).y - 1.0;
        if let Some(y) = self.offset[1] {
            state.offset.y = y;
        }
        if let Some(x) = self.offset[0] {
            state.offset.x = x;
        }

        let content_max = Rect::from_min_size(
            inner.min - state.offset,
            vec2(if self.dirs[0] { f32::INFINITY } else { inner.width() }, if self.dirs[1] { f32::INFINITY } else { inner.height() }),
        );
        let layout = *ui.layout();
        let mut content = ui.new_child(content_max, layout);
        content.shrink_clip_rect(inner);
        let viewport = Rect::from_min_size(state.offset.to_vec2_pos(), inner.size());
        let result = add_contents(&mut content, viewport);
        let used = content.min_rect();
        let content_size = (used.max - content_max.min).max(Vec2::ZERO);

        let response = ui.interact(inner, id.with("area"), if self.drag { Sense::drag() } else { Sense::hover() });
        if self.enabled && ui.rect_contains_pointer(inner) && ctx.memory(|m| m.active.is_none()) {
            let delta = ctx.input(|i| i.smooth_scroll_delta);
            let mut used_delta = Vec2::ZERO;
            if self.dirs[1] && delta.y != 0.0 && content_size.y > inner.height() {
                state.offset.y -= delta.y;
                used_delta.y = delta.y;
            }
            if self.dirs[0] && content_size.x > inner.width() {
                let dx = if delta.x != 0.0 { delta.x } else if !self.dirs[1] { delta.y } else { 0.0 };
                state.offset.x -= dx;
                used_delta.x = dx;
                if !self.dirs[1] {
                    used_delta.y = delta.y;
                }
            }
            if used_delta != Vec2::ZERO {
                ctx.input_mut(|i| i.smooth_scroll_delta -= used_delta);
            }
        }
        if self.drag && response.dragged() {
            state.offset -= response.drag_delta();
        }
        if let Some(target) = ctx.take_scroll_target_in(used) {
            if self.dirs[1] {
                if target.min.y < inner.min.y {
                    state.offset.y -= inner.min.y - target.min.y;
                } else if target.max.y > inner.max.y {
                    state.offset.y += target.max.y - inner.max.y;
                }
            }
            if self.dirs[0] {
                if target.min.x < inner.min.x {
                    state.offset.x -= inner.min.x - target.min.x;
                } else if target.max.x > inner.max.x {
                    state.offset.x += target.max.x - inner.max.x;
                }
            }
        }

        let max = max_offset(content_size);
        if self.stick_to_bottom && was_at_bottom {
            state.offset.y = max.y;
        }
        if self.stick_to_right && state.offset.x >= max.x - 1.0 {
            state.offset.x = max.x;
        }

        let v = &s.visuals;
        let thumb_color = v.weak_text_color();
        for axis in [1usize, 0] {
            let needed = if axis == 1 { need_v } else { need_h };
            if !needed && self.visibility != ScrollBarVisibility::AlwaysVisible {
                continue;
            }
            let (track, len, content_len, view_len) = if axis == 1 {
                (Rect::from_min_max(pos2(outer.max.x - bar, inner.min.y), pos2(outer.max.x - s.spacing.scroll.bar_outer_margin, inner.max.y)), inner.height(), content_size.y, inner.height())
            } else {
                (Rect::from_min_max(pos2(inner.min.x, outer.max.y - bar), pos2(inner.max.x, outer.max.y - s.spacing.scroll.bar_outer_margin)), inner.width(), content_size.x, inner.width())
            };
            if content_len <= 0.0 {
                continue;
            }
            let thumb_len = (len * view_len / content_len).clamp(24.0, len);
            let maxo = if axis == 1 { max.y } else { max.x };
            let off = if axis == 1 { state.offset.y } else { state.offset.x };
            let t = if maxo > 0.0 { (off / maxo).clamp(0.0, 1.0) } else { 0.0 };
            let start = t * (len - thumb_len);
            let thumb = if axis == 1 { Rect::from_min_size(pos2(track.min.x, track.min.y + start), vec2(track.width(), thumb_len)) } else { Rect::from_min_size(pos2(track.min.x + start, track.min.y), vec2(thumb_len, track.height())) };
            let r = ui.interact(track, id.with(("bar", axis)), Sense::click_and_drag());
            if r.dragged() {
                let d = r.drag_delta();
                let dd = if axis == 1 { d.y } else { d.x };
                let k = if len - thumb_len > 0.0 { maxo / (len - thumb_len) } else { 0.0 };
                if axis == 1 { state.offset.y += dd * k } else { state.offset.x += dd * k }
            } else if r.clicked() && let Some(p) = r.interact_pointer_pos() {
                let pos = if axis == 1 { p.y - track.min.y } else { p.x - track.min.x };
                let page = view_len * 0.9 * if pos < start { -1.0 } else { 1.0 };
                if axis == 1 { state.offset.y += page } else { state.offset.x += page }
            }
            if r.hovered() || r.dragged() {
                ctx.set_cursor_icon(CursorIcon::Default);
            }
            let active = r.hovered() || r.dragged();
            let w = if active { track.width().min(track.height()) } else { 5.0 };
            let shown = if axis == 1 { Rect::from_min_max(pos2(thumb.max.x - w, thumb.min.y), thumb.max) } else { Rect::from_min_max(pos2(thumb.min.x, thumb.max.y - w), thumb.max) };
            let alpha = if active { 0.9 } else { 0.55 };
            ui.painter().rect_filled(shown, w * 0.5, thumb_color.gamma_multiply(alpha));
        }

        state.offset = state.offset.max(Vec2::ZERO).min(max);
        let changed = state.content != content_size || state.viewport != inner.size() || !state.known;
        state.content = content_size;
        state.viewport = inner.size();
        state.known = true;
        if changed {
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.insert_temp(id, state));
        ui.advance_cursor_after_rect(outer);
        let _ = ui.auto_id();
        ScrollAreaOutput { inner: result, id, state, content_size, inner_rect: inner }
    }
}

trait ToPos {
    fn to_vec2_pos(self) -> crate::emath::Pos2;
}

impl ToPos for Vec2 {
    fn to_vec2_pos(self) -> crate::emath::Pos2 {
        pos2(self.x, self.y)
    }
}
