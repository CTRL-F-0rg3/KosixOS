use alloc::string::String;
use alloc::vec::Vec;

use vise::text::{self, Align, Weight};
use vise::Rect;

use crate::icons::{Icon, draw_icon};
use crate::input::Input;
use crate::ui::Ui;

const ROW: i32 = 30;
const SEPARATOR: i32 = 9;
const PAD: i32 = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub hint: String,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub separator: bool,
}

impl MenuItem {
    pub fn new(label: &str) -> MenuItem {
        MenuItem { label: label.into(), hint: String::new(), enabled: true, checked: None, separator: false }
    }

    pub fn hint(mut self, hint: &str) -> MenuItem {
        self.hint = hint.into();
        self
    }

    pub fn checked(mut self, on: bool) -> MenuItem {
        self.checked = Some(on);
        self
    }

    pub fn disabled(mut self) -> MenuItem {
        self.enabled = false;
        self
    }

    pub fn separator() -> MenuItem {
        MenuItem { separator: true, ..MenuItem::new("") }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuResult {
    None,
    Chosen(usize),
    Dismissed,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub items: Vec<MenuItem>,
    pub rect: Rect,
    hover: Option<usize>,
}

impl Menu {
    pub fn new(items: Vec<MenuItem>, anchor: Rect, screen: Rect, font: u16) -> Menu {
        let width = items
            .iter()
            .map(|i| text::measure(&i.label, font, Weight::Regular) + text::measure(&i.hint, font, Weight::Regular) + 72)
            .max()
            .unwrap_or(120)
            .max(180);
        let height = items.iter().map(|i| if i.separator { SEPARATOR } else { ROW }).sum::<i32>() + PAD * 2;
        let mut x = anchor.x;
        let mut y = anchor.bottom() + 6;
        if y + height > screen.bottom() {
            y = anchor.y - height - 6;
        }
        if x + width > screen.right() {
            x = screen.right() - width - 6;
        }
        Menu { items, rect: Rect::new(x.max(screen.x + 6), y.max(screen.y + 6), width, height), hover: None }
    }

    fn rows(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        let mut y = self.rect.y + PAD;
        self.items.iter().enumerate().map(move |(i, item)| {
            let h = if item.separator { SEPARATOR } else { ROW };
            let r = Rect::new(self.rect.x + PAD, y, self.rect.w - PAD * 2, h);
            y += h;
            (i, r)
        })
    }

    pub fn handle(&mut self, input: &Input) -> MenuResult {
        let over = input.inside && self.rect.contains(input.x, input.y);
        self.hover = if over { self.rows().find(|(i, r)| r.contains(input.x, input.y) && !self.items[*i].separator).map(|(i, _)| i) } else { None };
        if input.keys.iter().any(|k| k.usage == 0x29) {
            return MenuResult::Dismissed;
        }
        if input.pressed && !over {
            return MenuResult::Dismissed;
        }
        if input.released && over {
            if let Some(i) = self.hover.filter(|&i| self.items[i].enabled) {
                return MenuResult::Chosen(i);
            }
        }
        MenuResult::None
    }

    pub fn draw(&self, ui: &mut Ui) {
        let t = ui.theme;
        let p = t.palette;
        let font = t.metrics.font;
        ui.glass(self.rect, t.metrics.radius_small + 2);
        for (i, r) in self.rows() {
            let item = &self.items[i];
            if item.separator {
                ui.canvas.fill_rect(Rect::new(r.x + 8, r.y + r.h / 2, r.w - 16, 1), p.border);
                continue;
            }
            if self.hover == Some(i) && item.enabled {
                ui.canvas.fill_rounded(r, t.metrics.radius_small, p.accent.fade(0x60));
            }
            let color = if item.enabled { p.text } else { p.text_dim };
            if item.checked == Some(true) {
                draw_icon(ui.canvas, Icon::Check, Rect::new(r.x + 6, r.y + 7, 16, 16), p.accent.lighten(40));
            }
            let label = Rect::new(r.x + 28, r.y, r.w - 36, r.h);
            ui.canvas.text_aligned(label, &item.label, font, Weight::Regular, color, Align::Left);
            if !item.hint.is_empty() {
                ui.canvas.text_aligned(label, &item.hint, font, Weight::Regular, p.text_dim, Align::Right);
            }
        }
    }
}
