use crate::context::Context;
use crate::emath::{Align2, Pos2, Rect, Vec2, pos2, vec2};
use crate::id::{Id, LayerId, Order};
use crate::memory::AreaState;
use crate::response::{InnerResponse, Sense};
use crate::ui::Ui;

/// A floating region on its own layer (windows, popups, tooltips).
#[derive(Clone, Copy, Debug)]
pub struct Area {
    id: Id,
    movable: bool,
    interactable: bool,
    order: Order,
    default_pos: Option<Pos2>,
    fixed_pos: Option<Pos2>,
    anchor: Option<(Align2, Vec2)>,
    pivot: Align2,
    constrain: bool,
    enabled: bool,
    default_width: Option<f32>,
    pub(crate) menu: Option<Id>,
}

impl Area {
    pub fn new(id: Id) -> Area {
        Area { id, movable: true, interactable: true, order: Order::Middle, default_pos: None, fixed_pos: None, anchor: None, pivot: Align2::LEFT_TOP, constrain: true, enabled: true, default_width: None, menu: None }
    }

    pub fn id(mut self, id: Id) -> Self {
        self.id = id;
        self
    }

    pub fn layer(&self) -> LayerId {
        LayerId::new(self.order, self.id)
    }

    pub fn movable(mut self, v: bool) -> Self {
        self.movable = v;
        self.interactable |= v;
        self
    }

    pub fn interactable(mut self, v: bool) -> Self {
        self.interactable = v;
        self.movable &= v;
        self
    }

    pub fn order(mut self, order: Order) -> Self {
        self.order = order;
        self
    }

    pub fn default_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.default_pos = Some(p.into());
        self
    }

    pub fn fixed_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.fixed_pos = Some(p.into());
        self.movable = false;
        self
    }

    pub fn current_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.fixed_pos = Some(p.into());
        self
    }

    pub fn anchor(mut self, align: Align2, offset: impl Into<Vec2>) -> Self {
        self.anchor = Some((align, offset.into()));
        self.movable = false;
        self
    }

    pub fn pivot(mut self, pivot: Align2) -> Self {
        self.pivot = pivot;
        self
    }

    pub fn constrain(mut self, v: bool) -> Self {
        self.constrain = v;
        self
    }

    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }

    pub fn default_width(mut self, w: f32) -> Self {
        self.default_width = Some(w);
        self
    }

    pub fn is_open(&self, ctx: &Context) -> bool {
        ctx.memory(|m| m.areas.contains_key(&self.id))
    }

    pub fn show<R>(self, ctx: &Context, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let screen = ctx.screen_rect();
        let frame = ctx.frame_nr();
        let layer = self.layer();
        let prev = ctx.memory(|m| m.areas.get(&self.id).copied());
        let size = prev.map_or(Vec2::ZERO, |s| s.size);
        let mut min = match (self.fixed_pos, self.anchor, prev) {
            (_, Some((align, offset)), _) => align.align_size_within_rect(size, screen).min + offset,
            (Some(p), _, _) => pos2(p.x - size.x * self.pivot.x().to_factor(), p.y - size.y * self.pivot.y().to_factor()),
            (None, None, Some(s)) => s.pivot_pos,
            (None, None, None) => {
                let p = self.default_pos.unwrap_or(screen.min + vec2(48.0, 48.0));
                pos2(p.x - size.x * self.pivot.x().to_factor(), p.y - size.y * self.pivot.y().to_factor())
            }
        };
        if self.constrain && size.x > 0.0 {
            min.x = min.x.min(screen.max.x - size.x).max(screen.min.x);
            min.y = min.y.min(screen.max.y - size.y).max(screen.min.y);
        }
        let rect = Rect::from_min_size(min, size);
        if self.movable && self.enabled {
            let r = ctx.interact(layer, screen, rect, self.id.with("move"), Sense::drag(), true, false);
            if r.dragged() {
                min += r.drag_delta();
            }
        }
        let width = self.default_width.unwrap_or(screen.max.x - min.x);
        let max = Rect::from_min_size(min, vec2(width.max(0.0), (screen.max.y - min.y).max(0.0)));
        let mut ui = Ui::new(ctx.clone(), layer, self.id, max, screen);
        ui.menu = self.menu;
        if !self.enabled {
            ui.set_enabled(false);
        }
        let inner = add_contents(&mut ui);
        let used = ui.min_rect();
        let state = AreaState { pivot_pos: min, size: used.max - min, interactable: self.interactable, last_frame: frame };
        if prev.is_none_or(|p| p.size != state.size) {
            ctx.request_repaint();
        }
        ctx.memory_mut(|m| m.areas.insert(self.id, state));
        let rect = state.rect();
        if self.interactable {
            ctx.register_area(layer, rect);
        }
        let response = ctx.interact(layer, screen, rect, self.id, Sense::hover(), true, false);
        InnerResponse::new(inner, response)
    }
}
