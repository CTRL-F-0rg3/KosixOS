use crate::context::CursorIcon;
use crate::emath::{Vec2, pos2, vec2};
use crate::id::Id;
use crate::response::{Response, Sense};
use crate::shape::{Shape, triangle};
use crate::style::{Stroke, TextStyle};
use crate::text::WidgetText;
use crate::ui::Ui;

pub struct CollapsingResponse<R> {
    pub header_response: Response,
    pub body_response: Option<Response>,
    pub body_returned: Option<R>,
    pub openness: f32,
}

impl<R> CollapsingResponse<R> {
    pub fn fully_closed(&self) -> bool {
        self.openness <= 0.0
    }

    pub fn fully_open(&self) -> bool {
        self.openness >= 1.0
    }
}

pub struct CollapsingHeader {
    text: WidgetText,
    default_open: bool,
    open: Option<bool>,
    id_salt: Option<Id>,
    enabled: bool,
    show_background: bool,
}

impl CollapsingHeader {
    pub fn new(text: impl Into<WidgetText>) -> CollapsingHeader {
        CollapsingHeader { text: text.into(), default_open: false, open: None, id_salt: None, enabled: true, show_background: false }
    }

    pub fn default_open(mut self, v: bool) -> Self {
        self.default_open = v;
        self
    }

    pub fn open(mut self, v: Option<bool>) -> Self {
        self.open = v;
        self
    }

    pub fn id_source(self, salt: impl std::hash::Hash) -> Self {
        self.id_salt(salt)
    }

    pub fn id_salt(mut self, salt: impl std::hash::Hash) -> Self {
        self.id_salt = Some(Id::new(salt));
        self
    }

    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }

    pub fn show_background(mut self, v: bool) -> Self {
        self.show_background = v;
        self
    }

    pub fn show<R>(self, ui: &mut Ui, add_body: impl FnOnce(&mut Ui) -> R) -> CollapsingResponse<R> {
        let id = match self.id_salt {
            Some(s) => ui.id().with(s),
            None => ui.id().with(self.text.text()),
        };
        let mut open: bool = ui.data(|d| d.get_temp(id)).unwrap_or(self.default_open);
        if let Some(o) = self.open {
            open = o;
        }
        let s = ui.style().clone();
        let galley = self.text.into_galley(&s, None, TextStyle::Button, s.visuals.text_color());
        let icon = s.spacing.icon_width;
        let avail = ui.available_size_before_wrap().x;
        let width = if avail.is_finite() { avail } else { galley.size().x + icon + 16.0 };
        let size = vec2(width, s.spacing.interact_size.y.max(galley.size().y + 4.0));
        let (rect, mut header) = ui.allocate_exact_size(size, Sense::click());
        if header.clicked() && self.enabled {
            open = !open;
            header.mark_changed();
        }
        if header.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let openness = ui.ctx().animate_bool(id.with("anim"), open);
        let w = *s.visuals.widgets.style(&header);
        if header.hovered() || self.show_background {
            ui.painter().rect_filled(rect, w.corner_radius, w.weak_bg_fill);
        }
        let c = pos2(rect.min.x + icon * 0.5 + 2.0, rect.center().y);
        ui.painter().add(Shape::convex_polygon(triangle(c, 9.0, openness * std::f32::consts::FRAC_PI_2), w.text_color(), Stroke::NONE));
        let pos = pos2(rect.min.x + icon + 6.0, rect.center().y - galley.size().y * 0.5).round();
        ui.painter().galley(pos, galley, w.text_color());
        ui.data_mut(|d| d.insert_temp(id, open));
        let mut body_response = None;
        let mut body_returned = None;
        if open || openness > 0.0 {
            let r = ui.indent(id, |ui| {
                if openness < 1.0 {
                    ui.set_opacity(openness);
                }
                add_body(ui)
            });
            body_returned = Some(r.inner);
            body_response = Some(r.response);
        }
        let _ = Vec2::ZERO;
        CollapsingResponse { header_response: header, body_response, body_returned: if open { body_returned } else { None }, openness }
    }
}
