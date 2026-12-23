use crate::containers::{Area, Frame};
use crate::context::Context;
use crate::emath::{Align, Pos2, vec2};
use crate::id::{Id, Order};
use crate::layout::Layout;
use crate::response::{InnerResponse, Response};
use crate::ui::Ui;

/// Shows `add_contents` in a frame on the popup layer at `pos`.
pub(crate) fn popup_at<R>(ctx: &Context, id: Id, pos: Pos2, min_width: f32, menu: bool, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let style = ctx.style();
    let width = ctx.memory(|m| m.areas.get(&id).map(|a| a.size.x)).unwrap_or(min_width + style.spacing.menu_margin.sum().x);
    let mut area = Area::new(id).order(Order::Foreground).fixed_pos(pos).constrain(true).default_width(width);
    if menu {
        area.menu = Some(id);
    }
    area.show(ctx, |ui| {
        Frame::popup(&style)
            .show(ui, |ui| {
                ui.set_min_width(min_width);
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    add_contents(ui)
                })
                .inner
            })
            .inner
    })
}

pub fn popup_below_widget<R>(ui: &Ui, popup_id: Id, widget: &Response, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    if !ui.memory(|m| m.is_popup_open(popup_id)) {
        return None;
    }
    let pos = widget.rect.left_bottom() + vec2(0.0, 4.0);
    Some(popup_at(ui.ctx(), popup_id, pos, widget.rect.width(), false, add_contents).inner)
}

pub fn popup_above_or_below_widget<R>(ui: &Ui, popup_id: Id, widget: &Response, _above: crate::AboveOrBelow, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    popup_below_widget(ui, popup_id, widget, add_contents)
}

pub fn show_tooltip<R>(ctx: &Context, id: Id, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let pos = ctx.pointer_hover_pos()? + vec2(14.0, 18.0);
    let style = ctx.style();
    let area = Area::new(id.with("tooltip")).order(Order::Tooltip).fixed_pos(pos).interactable(false).default_width(style.spacing.tooltip_width);
    Some(
        area.show(ctx, |ui| {
            Frame::popup(&style).show(ui, add_contents).inner
        })
        .inner,
    )
}

pub fn show_tooltip_at_pointer<R>(ctx: &Context, id: Id, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    show_tooltip(ctx, id, add_contents)
}

pub fn show_tooltip_text(ctx: &Context, id: Id, text: impl Into<crate::WidgetText>) -> Option<()> {
    show_tooltip(ctx, id, |ui| {
        ui.label(text);
    })
}

pub(crate) fn context_menu<R>(response: &Response, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    let ctx = &response.ctx;
    let id = response.id.with("context_menu");
    if response.secondary_clicked() {
        let pos = response.interact_pointer_pos().unwrap_or(response.rect.center());
        ctx.memory_mut(|m| {
            m.open_popup(id);
            m.data.insert_temp(id, pos);
        });
    }
    if !ctx.memory(|m| m.is_popup_open(id)) {
        return None;
    }
    let pos: Pos2 = ctx.data(|d| d.get_temp(id)).unwrap_or(response.rect.center());
    let width = ctx.style().spacing.menu_width;
    Some(popup_at(ctx, id, pos, width, true, add_contents))
}
