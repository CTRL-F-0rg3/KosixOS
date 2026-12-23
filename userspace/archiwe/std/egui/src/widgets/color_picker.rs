use crate::color::{Color32, Hsva};
use crate::containers::popup;
use crate::emath::{Rect, vec2};
use crate::response::{Response, Sense};
use crate::style::Stroke;
use crate::ui::Ui;
use crate::widgets::Slider;

fn checker(ui: &Ui, rect: Rect) {
    let p = ui.painter().with_clip_rect(rect);
    let s = 6.0;
    let mut y = rect.min.y;
    let mut row = 0;
    while y < rect.max.y {
        let mut x = rect.min.x + if row % 2 == 0 { 0.0 } else { s };
        while x < rect.max.x {
            p.rect_filled(Rect::from_min_size(crate::emath::pos2(x, y), vec2(s, s)), 0.0, Color32::from_gray(200));
            x += 2.0 * s;
        }
        y += s;
        row += 1;
    }
}

pub fn show_color(ui: &mut Ui, color: Color32, size: crate::emath::Vec2) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 4.0, Color32::WHITE);
    checker(ui, rect.shrink(1.0));
    ui.painter().rect(rect, 4.0, color, Stroke::new(1.0, ui.visuals().widgets.inactive.bg_stroke.color));
    response
}

/// HSV sliders and a hex field for `color`.
pub fn color_picker_color32(ui: &mut Ui, color: &mut Color32) -> bool {
    let mut hsva = Hsva::from(*color);
    let before = *color;
    show_color(ui, *color, vec2(ui.spacing().slider_width + 60.0, 28.0));
    ui.add(Slider::new(&mut hsva.h, 0.0..=1.0).text("odcień").show_value(false));
    ui.add(Slider::new(&mut hsva.s, 0.0..=1.0).text("nasycenie").show_value(false));
    ui.add(Slider::new(&mut hsva.v, 0.0..=1.0).text("jasność").show_value(false));
    ui.add(Slider::new(&mut hsva.a, 0.0..=1.0).text("krycie").show_value(false));
    let next = Color32::from(hsva);
    if next != before {
        *color = next;
    }
    let mut hex = format!("#{:02x}{:02x}{:02x}{:02x}", color.r(), color.g(), color.b(), color.a());
    let r = ui.add(crate::widgets::TextEdit::singleline(&mut hex).desired_width(110.0).font(crate::style::FontId::monospace(13.0)));
    if r.changed()
        && let Ok(c) = Color32::from_hex(&hex) {
            *color = c;
        }
    *color != before
}

pub fn color_edit_button_srgba(ui: &mut Ui, color: &mut Color32) -> Response {
    let size = vec2(ui.spacing().interact_size.y * 1.6, ui.spacing().interact_size.y);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(rect, 6.0, Color32::WHITE);
    checker(ui, rect.shrink(2.0));
    let w = *ui.visuals().widgets.style(&response);
    ui.painter().rect(rect, 6.0, *color, w.bg_stroke);
    let id = response.id.with("picker");
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let changed = popup::popup_below_widget(ui, id, &response, |ui| color_picker_color32(ui, color));
    if changed == Some(true) {
        response.mark_changed();
    }
    response
}
