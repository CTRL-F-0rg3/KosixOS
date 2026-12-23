use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::i18n::{tr, trf};
use sys_app::sys_theme::windows::{ANY_WINDOW, Rule, WindowRules, alpha_to_percent};
use sys_app::sys_widgets::{Column, Row, Ui, child, id};
use sys_app::vise::Rect;
use sys_app::wire::{Decoration, Opacity};

const DECORATIONS: [(Decoration, &str); 3] = [(Decoration::System, "Systemowe"), (Decoration::Client, "Aplikacji"), (Decoration::None, "Brak")];

fn percent_slider(ui: &mut Ui, col: &mut Column, key: &str, label: &str, value: &mut i32) {
    ui.label(col.next(20), &trf(label, &[&format!("{value}")]));
    ui.slider(id(key), col.next(26).with_w(300), value, 10, 100);
}

fn decoration_picker(ui: &mut Ui, rect: Rect, key: &str, value: &mut Decoration) {
    let mut row = Row::new(rect, 6);
    let width = (rect.w - 12) / 3;
    for (i, (decoration, name)) in DECORATIONS.iter().enumerate() {
        if ui.button_with(child(id(key), i), row.next(width), tr(name), *value == *decoration).clicked {
            *value = *decoration;
        }
    }
}

fn opacity_percent(o: Opacity) -> (i32, i32) {
    (alpha_to_percent(o.active) as i32, alpha_to_percent(o.inactive) as i32)
}

fn opacity_from(active: i32, inactive: i32) -> Opacity {
    let alpha = |p: i32| (p.clamp(10, 100) * 255 / 100) as u8;
    Opacity { active: alpha(active), inactive: alpha(inactive) }
}

pub struct WindowsPage {
    rules: WindowRules,
    default_decoration: Decoration,
    active: i32,
    inactive: i32,
    selected: usize,
    scroll: i32,
    pattern: String,
    decoration: Decoration,
    rule_active: i32,
    rule_inactive: i32,
}

impl WindowsPage {
    pub fn load() -> WindowsPage {
        let rules = WindowRules::load();
        let (active, inactive) = opacity_percent(rules.default_opacity());
        WindowsPage {
            default_decoration: rules.defaults.decoration,
            rules,
            active,
            inactive,
            selected: 0,
            scroll: 0,
            pattern: String::new(),
            decoration: Decoration::System,
            rule_active: 100,
            rule_inactive: 100,
        }
    }

    fn rule_names(&self) -> Vec<String> {
        self.rules
            .rules
            .iter()
            .map(|r| match r.opacity {
                Some(o) => {
                    let (a, i) = opacity_percent(o);
                    format!("{} · {} · {a}% / {i}%", r.pattern, r.decoration.name())
                }
                None => format!("{} · {}", r.pattern, r.decoration.name()),
            })
            .collect()
    }

    fn save(&mut self) -> String {
        let opacity = opacity_from(self.active, self.inactive);
        self.rules.defaults = Rule { pattern: String::from(ANY_WINDOW), decoration: self.default_decoration, opacity: Some(opacity) };
        match self.rules.save() {
            Ok(()) => String::from(tr("Zapisano. Pulpit stosuje reguły od razu.")),
            Err(e) => trf("Nie można zapisać reguł okien: {}", &[e.message()]),
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, mut col: Column) -> Option<String> {
        ui.heading(col.next(32), tr("Okna"));
        ui.dim(col.next(20), tr("Dekoracje i przezroczystość okien. Kompozytor rysuje, pulpit decyduje według tych reguł."));
        col.skip(6);
        let rest = col.rest();
        let half = (rest.w - 24) / 2;
        let mut left = Column::new(Rect::new(rest.x, rest.y, half, rest.h), 6);
        let mut right = Column::new(Rect::new(rest.x + half + 24, rest.y, half, rest.h), 6);

        ui.label(left.next(22), tr("Wszystkie okna"));
        percent_slider(ui, &mut left, "windows.active", "Aktywne okno: {}% krycia", &mut self.active);
        percent_slider(ui, &mut left, "windows.inactive", "Okna w tle: {}% krycia", &mut self.inactive);
        left.skip(4);
        ui.dim(left.next(20), tr("Dekoracje domyślnie"));
        decoration_picker(ui, left.next(34).with_w(half), "windows.default", &mut self.default_decoration);
        left.skip(10);
        let mut status = None;
        if ui.primary(left.next(36).with_w(160), tr("Zapisz")) {
            status = Some(self.save());
        }

        ui.label(right.next(22), tr("Reguły dla aplikacji"));
        let names = self.rule_names();
        let items: Vec<&str> = names.iter().map(String::as_str).collect();
        let list_h = (items.len() as i32 * 32 + 8).clamp(44, 140);
        let list = right.next(list_h);
        if items.is_empty() {
            ui.canvas.fill_rounded(list, ui.theme.metrics.radius_small, ui.theme.palette.surface_alt);
            ui.dim(list.inset_x(12), tr("Brak reguł: każde okno wygląda tak samo."));
        }
        ui.list(id("windows.rules"), list, &items, &mut self.selected, &mut self.scroll);
        if !self.rules.rules.is_empty() && ui.button(right.next(32).with_w(160), tr("Usuń regułę")) {
            self.rules.rules.remove(self.selected.min(self.rules.rules.len() - 1));
            self.selected = 0;
            status = Some(self.save());
        }
        right.skip(6);
        ui.text_field(id("windows.pattern"), right.next(34), &mut self.pattern, tr("Tytuł okna albo nazwa programu"));
        decoration_picker(ui, right.next(34).with_w(half), "windows.rule", &mut self.decoration);
        percent_slider(ui, &mut right, "windows.rule.active", "Aktywne: {}%", &mut self.rule_active);
        percent_slider(ui, &mut right, "windows.rule.inactive", "W tle: {}%", &mut self.rule_inactive);
        if ui.button(right.next(34).with_w(160), tr("Dodaj regułę")) {
            let pattern = String::from(self.pattern.trim());
            if pattern.is_empty() || pattern.contains('=') {
                status = Some(String::from(tr("Podaj tytuł okna albo nazwę programu (bez znaku =).")));
            } else {
                let opacity = (self.rule_active, self.rule_inactive) != (100, 100);
                self.rules.rules.retain(|r| r.pattern != pattern);
                self.rules.rules.push(Rule { pattern, decoration: self.decoration, opacity: opacity.then(|| opacity_from(self.rule_active, self.rule_inactive)) });
                self.pattern.clear();
                status = Some(self.save());
            }
        }
        status
    }
}
