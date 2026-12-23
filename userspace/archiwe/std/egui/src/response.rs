use crate::containers::popup;
use crate::context::{Context, CursorIcon};
use crate::emath::{Pos2, Rect, Vec2};
use crate::id::{Id, LayerId};
use crate::input::PointerButton;
use crate::text::WidgetText;
use crate::ui::Ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sense {
    pub click: bool,
    pub drag: bool,
    pub focusable: bool,
}

impl Sense {
    pub const fn hover() -> Sense {
        Sense { click: false, drag: false, focusable: false }
    }

    pub const fn focusable_noninteractive() -> Sense {
        Sense { click: false, drag: false, focusable: true }
    }

    pub const fn click() -> Sense {
        Sense { click: true, drag: false, focusable: true }
    }

    pub const fn drag() -> Sense {
        Sense { click: false, drag: true, focusable: true }
    }

    pub const fn click_and_drag() -> Sense {
        Sense { click: true, drag: true, focusable: true }
    }

    pub fn union(self, o: Sense) -> Sense {
        Sense { click: self.click || o.click, drag: self.drag || o.drag, focusable: self.focusable || o.focusable }
    }

    pub fn interactive(&self) -> bool {
        self.click || self.drag
    }
}

impl std::ops::BitOr for Sense {
    type Output = Sense;
    fn bitor(self, o: Sense) -> Sense {
        self.union(o)
    }
}

/// What happened to a widget this frame.
#[derive(Clone)]
pub struct Response {
    pub ctx: Context,
    pub layer_id: LayerId,
    pub id: Id,
    pub rect: Rect,
    pub interact_rect: Rect,
    pub sense: Sense,
    pub enabled: bool,
    pub(crate) contains_pointer: bool,
    pub(crate) hovered: bool,
    pub(crate) clicked: bool,
    pub(crate) double_clicked: bool,
    pub(crate) secondary_clicked: bool,
    pub(crate) middle_clicked: bool,
    pub(crate) is_pointer_button_down_on: bool,
    pub(crate) dragged: bool,
    pub(crate) drag_started: bool,
    pub(crate) drag_stopped: bool,
    pub(crate) interact_pointer_pos: Option<Pos2>,
    pub(crate) changed: bool,
}

impl Response {
    pub fn clicked(&self) -> bool {
        self.clicked
    }

    pub fn clicked_by(&self, button: PointerButton) -> bool {
        match button {
            PointerButton::Primary => self.clicked,
            PointerButton::Secondary => self.secondary_clicked,
            PointerButton::Middle => self.middle_clicked,
            _ => false,
        }
    }

    pub fn secondary_clicked(&self) -> bool {
        self.secondary_clicked
    }

    pub fn middle_clicked(&self) -> bool {
        self.middle_clicked
    }

    pub fn double_clicked(&self) -> bool {
        self.double_clicked
    }

    pub fn clicked_elsewhere(&self) -> bool {
        self.ctx.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| !self.rect.contains(p)))
    }

    pub fn hovered(&self) -> bool {
        self.hovered
    }

    pub fn contains_pointer(&self) -> bool {
        self.contains_pointer
    }

    pub fn is_pointer_button_down_on(&self) -> bool {
        self.is_pointer_button_down_on
    }

    pub fn dragged(&self) -> bool {
        self.dragged
    }

    pub fn dragged_by(&self, button: PointerButton) -> bool {
        self.dragged && button == PointerButton::Primary
    }

    pub fn drag_started(&self) -> bool {
        self.drag_started
    }

    pub fn drag_stopped(&self) -> bool {
        self.drag_stopped
    }

    pub fn drag_released(&self) -> bool {
        self.drag_stopped
    }

    pub fn drag_delta(&self) -> Vec2 {
        if self.dragged { self.ctx.input(|i| i.pointer.delta()) } else { Vec2::ZERO }
    }

    pub fn interact_pointer_pos(&self) -> Option<Pos2> {
        self.interact_pointer_pos
    }

    pub fn hover_pos(&self) -> Option<Pos2> {
        if self.hovered { self.ctx.input(|i| i.pointer.hover_pos()) } else { None }
    }

    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn mark_changed(&mut self) {
        self.changed = true;
    }

    pub fn has_focus(&self) -> bool {
        self.ctx.memory(|m| m.has_focus(self.id))
    }

    pub fn gained_focus(&self) -> bool {
        self.ctx.memory(|m| m.focus == Some(self.id) && m.focus_prev != Some(self.id))
    }

    pub fn lost_focus(&self) -> bool {
        self.ctx.memory(|m| m.focus != Some(self.id) && m.focus_prev == Some(self.id))
    }

    pub fn request_focus(&self) {
        self.ctx.memory_mut(|m| m.request_focus(self.id));
    }

    pub fn surrender_focus(&self) {
        self.ctx.memory_mut(|m| m.surrender_focus(self.id));
    }

    pub fn on_hover_cursor(self, cursor: CursorIcon) -> Self {
        if self.hovered {
            self.ctx.set_cursor_icon(cursor);
        }
        self
    }

    pub fn on_hover_text(self, text: impl Into<WidgetText>) -> Self {
        self.on_hover_ui(|ui| {
            ui.label(text);
        })
    }

    pub fn on_disabled_hover_text(self, text: impl Into<WidgetText>) -> Self {
        if self.enabled { self } else { self.on_hover_ui(|ui| {
            ui.label(text);
        }) }
    }

    pub fn on_hover_text_at_pointer(self, text: impl Into<WidgetText>) -> Self {
        self.on_hover_text(text)
    }

    pub fn on_hover_ui(self, add_contents: impl FnOnce(&mut Ui)) -> Self {
        if self.ctx.tooltip_due(self.id, self.hovered) {
            popup::show_tooltip(&self.ctx, self.id, add_contents);
        }
        self
    }

    /// Opens a popup menu on right click; returns the inner value while it is open.
    pub fn context_menu<R>(&self, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<crate::InnerResponse<R>> {
        popup::context_menu(self, add_contents)
    }

    pub fn scroll_to_me(&self, _align: Option<crate::emath::Align>) {
        self.ctx.request_scroll_to(self.rect);
    }

    pub fn highlight(self) -> Self {
        self
    }

    pub fn union(&self, o: Response) -> Response {
        let mut r = self.clone();
        r.rect = self.rect.union(o.rect);
        r.interact_rect = self.interact_rect.union(o.interact_rect);
        r.contains_pointer |= o.contains_pointer;
        r.hovered |= o.hovered;
        r.clicked |= o.clicked;
        r.double_clicked |= o.double_clicked;
        r.secondary_clicked |= o.secondary_clicked;
        r.middle_clicked |= o.middle_clicked;
        r.is_pointer_button_down_on |= o.is_pointer_button_down_on;
        r.dragged |= o.dragged;
        r.drag_started |= o.drag_started;
        r.drag_stopped |= o.drag_stopped;
        r.changed |= o.changed;
        r.interact_pointer_pos = r.interact_pointer_pos.or(o.interact_pointer_pos);
        r
    }

    pub fn widget_info(&self, _make: impl Fn() -> String) {}
}

impl std::ops::BitOr for Response {
    type Output = Response;
    fn bitor(self, o: Response) -> Response {
        self.union(o)
    }
}

impl std::ops::BitOrAssign for Response {
    fn bitor_assign(&mut self, o: Response) {
        *self = self.union(o);
    }
}

pub struct InnerResponse<R> {
    pub inner: R,
    pub response: Response,
}

impl<R> InnerResponse<R> {
    pub fn new(inner: R, response: Response) -> InnerResponse<R> {
        InnerResponse { inner, response }
    }
}
