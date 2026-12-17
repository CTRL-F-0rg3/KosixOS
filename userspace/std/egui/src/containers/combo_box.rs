use crate::containers::{ScrollArea, popup};
use crate::context::CursorIcon;
use crate::emath::{Rect, Vec2, pos2, vec2};
use crate::id::Id;
use crate::response::{InnerResponse, Response, Sense};
use crate::shape::Icon;
use crate::style::TextStyle;
use crate::text::WidgetText;
use crate::ui::Ui;

pub struct ComboBox {
    id_salt: Id,
    label: WidgetText,
    selected_text: WidgetText,
    width: Option<f32>,
    height: Option<f32>,
}

impl ComboBox {
    pub fn new(id_salt: impl std::hash::Hash, label: impl Into<WidgetText>) -> ComboBox {
        ComboBox { id_salt: Id::new(id_salt), label: label.into(), selected_text: WidgetText::default(), width: None, height: None }
    }

    pub fn from_label(label: impl Into<WidgetText>) -> ComboBox {
        let label = label.into();
        ComboBox { id_salt: Id::new(label.text()), label, selected_text: WidgetText::default(), width: None, height: None }
    }

    pub fn from_id_source(salt: impl std::hash::Hash) -> ComboBox {
        ComboBox::new(salt, "")
    }

    pub fn from_id_salt(salt: impl std::hash::Hash) -> ComboBox {
        ComboBox::new(salt, "")
    }

    pub fn selected_text(mut self, t: impl Into<WidgetText>) -> Self {
        self.selected_text = t.into();
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn wrap(self) -> Self {
        self
    }

    pub fn truncate(self) -> Self {
        self
    }

    pub fn show_ui<R>(self, ui: &mut Ui, menu_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        let label = self.label.clone();
        let r = ui.horizontal(|ui| {
            let id = ui.make_persistent_id(self.id_salt);
            let s = ui.style().clone();
            let width = self.width.unwrap_or(s.spacing.combo_width);
            let (rect, response) = ui.allocate_exact_size(vec2(width, s.spacing.interact_size.y), Sense::click());
            if response.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id));
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let open = ui.memory(|m| m.is_popup_open(id));
            let w = if open { s.visuals.widgets.open } else { *s.visuals.widgets.style(&response) };
            ui.painter().rect(rect, w.corner_radius, w.weak_bg_fill, w.bg_stroke);
            let pad = s.spacing.button_padding.x;
            let icon = Rect::from_min_size(pos2(rect.max.x - pad - 14.0, rect.center().y - 7.0), Vec2::splat(14.0));
            ui.painter().icon(if open { Icon::ChevronUp } else { Icon::ChevronDown }, icon, w.text_color());
            let g = self.selected_text.clone().into_galley(&s, None, TextStyle::Button, w.text_color());
            let max = (icon.min.x - rect.min.x - pad - 4.0) as i32;
            let g = if g.size().x > max as f32 {
                let f = g.format;
                crate::text::layout(vise::text::ellipsize(&g.text, f.size(), f.weight(), max), f, None)
            } else {
                g
            };
            ui.painter().galley(pos2(rect.min.x + pad, rect.center().y - g.size().y * 0.5).round(), g, w.text_color());
            let height = self.height.unwrap_or(s.spacing.combo_height);
            let inner = if open {
                let pos = rect.left_bottom() + vec2(0.0, 4.0);
                Some(
                    popup::popup_at(ui.ctx(), id, pos, width, true, |ui| {
                        ScrollArea::vertical().max_height(height).show(ui, menu_contents).inner
                    })
                    .inner,
                )
            } else {
                None
            };
            if !label.is_empty() {
                ui.label(label);
            }
            (inner, response)
        });
        let (inner, response): (Option<R>, Response) = r.inner;
        InnerResponse::new(inner, response)
    }

    pub fn show_index<T: Into<WidgetText>>(self, ui: &mut Ui, selected: &mut usize, len: usize, get: impl Fn(usize) -> T) -> Response {
        let current: WidgetText = get(*selected).into();
        let mut changed = false;
        let mut r = self
            .selected_text(current)
            .show_ui(ui, |ui| {
                for i in 0..len {
                    if ui.selectable_value(selected, i, get(i)).changed() {
                        changed = true;
                    }
                }
            })
            .response;
        if changed {
            r.mark_changed();
        }
        r
    }
}
