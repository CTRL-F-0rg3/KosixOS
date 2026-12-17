use crate::color::Color32;
use crate::containers::popup;
use crate::emath::{Rect, Vec2, pos2, vec2};
use crate::response::{InnerResponse, Sense};
use crate::shape::Icon;
use crate::style::{Stroke, TextStyle};
use crate::text::WidgetText;
use crate::ui::Ui;

/// A horizontal menu bar: put [`Ui::menu_button`]s in it.
pub fn bar<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    ui.horizontal(|ui| {
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_stroke = Stroke::NONE;
        ui.spacing_mut().item_spacing.x = 2.0;
        add_contents(ui)
    })
}

/// Newer egui spelling of [`bar`].
#[derive(Default)]
pub struct MenuBar;

impl MenuBar {
    pub fn new() -> MenuBar {
        MenuBar
    }

    pub fn ui<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        bar(ui, add_contents)
    }
}

pub fn menu_button<R>(ui: &mut Ui, title: impl Into<WidgetText>, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
    let s = ui.style().clone();
    let title = title.into();
    let parent = ui.menu;
    let galley = title.into_galley(&s, None, TextStyle::Button, s.visuals.text_color());
    let pad = s.spacing.button_padding;
    let arrow = if parent.is_some() { s.spacing.icon_width + 8.0 } else { 0.0 };
    let size = vec2(galley.size().x + pad.x * 2.0 + arrow, s.spacing.interact_size.y);
    let (rect, response) = ui.allocate_at_least(size, Sense::click());
    let id = response.id.with("menu");
    let open = ui.memory(|m| m.is_popup_open(id));
    match parent {
        None => {
            if response.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id));
            } else if response.hovered() && !open && ui.memory(|m| m.any_popup_open()) {
                ui.memory_mut(|m| m.open_popup(id));
            }
        }
        Some(p) => {
            if (response.hovered() || response.clicked()) && !open {
                ui.memory_mut(|m| m.open_child_popup(p, id));
            }
        }
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    let w = if open { s.visuals.widgets.open } else { *s.visuals.widgets.style(&response) };
    if open || response.hovered() {
        ui.painter().rect_filled(rect, w.corner_radius, if open { s.visuals.selection.bg_fill } else { w.weak_bg_fill });
    }
    ui.painter().galley(pos2(rect.min.x + pad.x, rect.center().y - galley.size().y * 0.5).round(), galley, w.text_color());
    if parent.is_some() {
        let r = Rect::from_min_size(pos2(rect.max.x - pad.x - 14.0, rect.center().y - 7.0), Vec2::splat(14.0));
        ui.painter().icon(Icon::ChevronRight, r, w.text_color());
    }
    let inner = open.then(|| {
        let pos = if parent.is_some() { rect.right_top() + vec2(4.0, -6.0) } else { rect.left_bottom() + vec2(0.0, 4.0) };
        popup::popup_at(ui.ctx(), id, pos, s.spacing.menu_width, true, add_contents).inner
    });
    InnerResponse::new(inner, response)
}

pub fn context_menu<R>(response: &crate::Response, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    popup::context_menu(response, add_contents)
}
