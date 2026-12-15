use alloc::string::String;
use alloc::vec::Vec;

use vise::text::{Align, Weight};
use vise::{Color, Rect};

use crate::app::{App, app_tile_of};
use crate::input::Input;
use crate::ui::{TextEdit, Ui, child, id};

const CELL: i32 = 112;
const TILE: i32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridResult {
    None,
    Launch(usize),
    Close,
}

#[derive(Default)]
pub struct AppGrid {
    pub query: String,
    selected: usize,
}

impl AppGrid {
    pub fn reset(&mut self) {
        self.query.clear();
        self.selected = 0;
    }

    pub fn filter<'a>(&self, apps: &'a [App]) -> Vec<(usize, &'a App)> {
        let q = self.query.trim().to_lowercase();
        apps.iter().enumerate().filter(|(_, a)| q.is_empty() || a.name.to_lowercase().contains(&q) || a.id.contains(&q)).collect()
    }

    pub fn area(screen: Rect) -> Rect {
        let w = (screen.w * 7 / 10).min(CELL * 7 + 48);
        let h = (screen.h * 7 / 10).min(CELL * 4 + 120);
        screen.centered(w, h)
    }

    pub fn show(&mut self, ui: &mut Ui, screen: Rect, apps: &[App]) -> GridResult {
        let input: &Input = ui.input;
        ui.canvas.fill_rect(screen, Color::rgba(0, 0, 0, 0x70));
        let panel = AppGrid::area(screen);
        let outside = input.pressed && !panel.contains(input.x, input.y);
        ui.glass(panel, ui.theme.metrics.radius + 6);
        let search = Rect::new(panel.x + 24, panel.y + 24, panel.w - 48, 40);
        ui.state_focus(id("grid.search"));
        let edit = ui.text_field(id("grid.search"), search, &mut self.query, rt::i18n::tr("Szukaj aplikacji…"));
        let hits = self.filter(apps);
        let cols = ((panel.w - 48) / CELL).max(1) as usize;
        let mut moved = false;
        for key in input.keys.iter() {
            match key.usage {
                0x4F => self.selected += 1,
                0x50 => self.selected = self.selected.saturating_sub(1),
                0x51 => self.selected += cols,
                0x52 => self.selected = self.selected.saturating_sub(cols),
                _ => continue,
            }
            moved = true;
        }
        if edit == TextEdit::Changed && !moved {
            self.selected = 0;
        }
        self.selected = self.selected.min(hits.len().saturating_sub(1));
        let grid = Rect::new(panel.x + 24, search.bottom() + 24, panel.w - 48, panel.bottom() - search.bottom() - 48);
        let left = grid.x + (grid.w - cols as i32 * CELL) / 2;
        let mut result = match edit {
            TextEdit::Submitted => hits.get(self.selected).map_or(GridResult::None, |(i, _)| GridResult::Launch(*i)),
            TextEdit::Cancelled => GridResult::Close,
            _ => GridResult::None,
        };
        let theme = ui.theme;
        for (n, (index, app)) in hits.iter().enumerate() {
            let cell = Rect::new(left + (n % cols) as i32 * CELL, grid.y + (n / cols) as i32 * CELL, CELL, CELL);
            if cell.bottom() > grid.bottom() {
                break;
            }
            let r = ui.interact(child(id("grid.cell"), *index), cell);
            if r.hovered {
                ui.hand();
            }
            if r.hovered || n == self.selected {
                ui.canvas.fill_rounded(cell.inset(4), theme.metrics.radius, theme.palette.hover);
            }
            let tile = Rect::new(cell.x + (CELL - TILE) / 2, cell.y + 12, TILE, TILE);
            app_tile_of(ui.canvas, tile, Some(app), app.color);
            let label = Rect::new(cell.x + 4, tile.bottom() + 6, CELL - 8, 20);
            ui.text(label, &app.name, theme.metrics.font_small, Weight::Medium, theme.palette.text, Align::Center);
            if r.clicked {
                result = GridResult::Launch(*index);
            }
        }
        if hits.is_empty() {
            ui.text(grid, rt::i18n::tr("Brak wyników"), theme.metrics.font, Weight::Regular, theme.palette.text_dim, Align::Center);
        }
        if outside && result == GridResult::None {
            return GridResult::Close;
        }
        result
    }
}
