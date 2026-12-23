//! Showcase of the KosixOS egui: widgets, layouts, windows and painting.

use eframe::egui::{self, Align, Color32, Icon, Layout, RichText, ScrollArea, Sense, Stroke, Vec2, pos2, vec2};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Widgets,
    Layout,
    Painting,
    Editor,
}

impl Page {
    const ALL: [Page; 4] = [Page::Widgets, Page::Layout, Page::Painting, Page::Editor];

    fn name(self) -> &'static str {
        match self {
            Page::Widgets => "Kontrolki",
            Page::Layout => "Układ",
            Page::Painting => "Rysowanie",
            Page::Editor => "Edytor",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Page::Widgets => Icon::Apps,
            Page::Layout => Icon::Window,
            Page::Painting => Icon::Image,
            Page::Editor => Icon::Text,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Size {
    Small,
    Medium,
    Large,
}

struct Demo {
    page: Page,
    name: String,
    password: String,
    agree: bool,
    size: Size,
    volume: f32,
    count: i32,
    speed: f64,
    color: Color32,
    fruit: usize,
    progress: f32,
    notes: String,
    strokes: Vec<Vec<egui::Pos2>>,
    about: bool,
    settings: bool,
    tags: Vec<&'static str>,
    clicks: u32,
}

impl Demo {
    fn new(cc: &eframe::CreationContext) -> Demo {
        let name = cc.storage.and_then(|s| s.get_string("name")).unwrap_or_default();
        Demo {
            page: Page::Widgets,
            name,
            password: String::new(),
            agree: true,
            size: Size::Medium,
            volume: 0.6,
            count: 3,
            speed: 1.5,
            color: Color32::from_rgb(139, 92, 246),
            fruit: 0,
            progress: 0.35,
            notes: String::from("Pierwsza linia\nDruga linia\n\nTo jest egui działające na vise."),
            strokes: Vec::new(),
            about: false,
            settings: false,
            tags: vec!["kosix", "egui", "vise", "rust", "no_std", "wire", "aurora", "kompozytor", "motyw"],
            clicks: 0,
        }
    }

    fn widgets(&mut self, ui: &mut egui::Ui) {
        ui.heading("Kontrolki");
        ui.label("Te same wywołania co w egui: ui.button, ui.checkbox, Slider, ComboBox…");
        ui.add_space(6.0);
        egui::Grid::new("form").num_columns(2).striped(true).show(ui, |ui| {
            ui.label("Imię");
            ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("wpisz imię"));
            ui.end_row();

            ui.label("Hasło");
            ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
            ui.end_row();

            ui.label("Rozmiar");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.size, Size::Small, "mały");
                ui.radio_value(&mut self.size, Size::Medium, "średni");
                ui.radio_value(&mut self.size, Size::Large, "duży");
            });
            ui.end_row();

            ui.label("Głośność");
            ui.add(egui::Slider::new(&mut self.volume, 0.0..=1.0).suffix(" ").fixed_decimals(2));
            ui.end_row();

            ui.label("Liczba");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.count).range(0..=99));
                if ui.small_button("−").clicked() {
                    self.count -= 1;
                }
                if ui.small_button("+").clicked() {
                    self.count += 1;
                }
            });
            ui.end_row();

            ui.label("Prędkość");
            ui.add(egui::Slider::new(&mut self.speed, 0.0..=5.0).step_by(0.5).text("x"));
            ui.end_row();

            ui.label("Owoc");
            let fruits = ["jabłko", "gruszka", "śliwka", "wiśnia"];
            egui::ComboBox::from_id_salt("fruit").show_index(ui, &mut self.fruit, fruits.len(), |i| fruits[i]);
            ui.end_row();

            ui.label("Kolor");
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba(&mut self.color);
                ui.colored_label(self.color, "■ podgląd");
            });
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.checkbox(&mut self.agree, "Zgadzam się na wszystko");
        ui.horizontal(|ui| {
            if ui.button("Zwykły").clicked() {
                self.clicks += 1;
            }
            if ui.add(egui::Button::new("Główny").primary()).clicked() {
                self.clicks += 1;
            }
            if ui.add(egui::Button::icon_and_text(Icon::Folder, "Z ikoną")).on_hover_text("Ikony z zestawu KosixOS").clicked() {
                self.clicks += 1;
            }
            ui.icon_button(Icon::Settings).on_hover_text("Ustawienia");
            ui.label(format!("kliknięcia: {}", self.clicks));
        });
        ui.add(egui::ProgressBar::new(self.progress).show_percentage());
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Wczytywanie…");
            ui.hyperlink_to("strona egui", "https://www.egui.rs");
        });
        ui.collapsing("Więcej", |ui| {
            ui.label(RichText::new("Pogrubiony").strong());
            ui.label(RichText::new("Słaby").weak());
            ui.label(RichText::new("kod_w_tekście()").code());
            ui.label(RichText::new("Kolorowy").color(Color32::from_rgb(34, 197, 94)));
            ui.label(RichText::new("Mały tekst").small());
            ui.label("Długi tekst zawija się automatycznie, gdy brakuje miejsca w pionowym układzie, dokładnie tak jak w egui.");
        });
    }

    fn layout(&mut self, ui: &mut egui::Ui) {
        ui.heading("Układ");
        ui.label("horizontal_wrapped:");
        ui.horizontal_wrapped(|ui| {
            for t in &self.tags {
                let _ = ui.selectable_label(false, *t);
            }
        });
        ui.separator();
        ui.label("columns(3):");
        ui.columns(3, |cols| {
            for (i, c) in cols.iter_mut().enumerate() {
                c.group(|ui| {
                    ui.label(RichText::new(format!("Kolumna {}", i + 1)).strong());
                    ui.label("treść kolumny");
                });
            }
        });
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.button("Zapisz");
            ui.button("Anuluj");
            ui.label("right_to_left:");
        });
        ui.separator();
        ui.label("ScrollArea z 200 wierszami (show_rows):");
        let row_h = ui.text_style_height(&egui::TextStyle::Body);
        egui::Frame::canvas(ui.style()).show(ui, |ui| {
            ScrollArea::vertical().max_height(180.0).auto_shrink([false, true]).show_rows(ui, row_h, 200, |ui, rows| {
                for r in rows {
                    ui.label(format!("Wiersz {r}"));
                }
            });
        });
    }

    fn painting(&mut self, ui: &mut egui::Ui) {
        ui.heading("Rysowanie");
        ui.horizontal(|ui| {
            ui.label("Rysuj przeciągając myszą.");
            if ui.button("Wyczyść").clicked() {
                self.strokes.clear();
            }
        });
        let size = vec2(ui.available_width(), (ui.available_height() - 8.0).max(200.0));
        let (response, painter) = ui.allocate_painter(size, Sense::drag());
        let rect = response.rect;
        painter.rect(rect, 10.0, ui.visuals().extreme_bg_color, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
        if response.drag_started() {
            self.strokes.push(Vec::new());
        }
        if let (true, Some(p)) = (response.dragged(), response.interact_pointer_pos())
            && let Some(last) = self.strokes.last_mut()
            && last.last() != Some(&p) {
                last.push(p);
            }
        for s in &self.strokes {
            if s.len() > 1 {
                painter.line(s.clone(), Stroke::new(3.0, self.color));
            }
        }
        let c = rect.center();
        painter.circle_stroke(c, 40.0, Stroke::new(2.0, ui.visuals().accent.gamma_multiply(0.4)));
        painter.text(rect.left_top() + vec2(12.0, 10.0), egui::Align2::LEFT_TOP, format!("{} linii", self.strokes.len()), egui::FontId::proportional(13.0), ui.visuals().weak_text_color());
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        ui.heading("Edytor");
        ui.label(format!("{} znaków, {} linii", self.notes.chars().count(), self.notes.lines().count()));
        ScrollArea::vertical().show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.notes).desired_width(f32::INFINITY).desired_rows(12).code_editor());
        });
    }
}

impl eframe::App for Demo {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Plik", |ui| {
                    if ui.button("Wyczyść rysunek").clicked() {
                        self.strokes.clear();
                    }
                    ui.menu_button("Przejdź do", |ui| {
                        for p in Page::ALL {
                            if ui.button(p.name()).clicked() {
                                self.page = p;
                            }
                        }
                    });
                    ui.separator();
                    if ui.add(egui::Button::new("Zamknij").shortcut_text("Ctrl+Q")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Widok", |ui| {
                    ui.checkbox(&mut self.settings, "Okno ustawień");
                });
                ui.menu_button("Pomoc", |ui| {
                    if ui.button("O programie").clicked() {
                        self.about = true;
                    }
                });
            });
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.small(format!("strona: {}", self.page.name()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.small(egui::API_VERSION);
                });
            });
        });
        egui::SidePanel::left("pages").default_width(180.0).show(ctx, |ui| {
            ui.add_space(4.0);
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                for p in Page::ALL {
                    ui.horizontal(|ui| {
                        ui.icon(p.icon());
                        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                            ui.selectable_value(&mut self.page, p, p.name());
                        });
                    });
                }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Widgets => {
                ScrollArea::vertical().show(ui, |ui| self.widgets(ui));
            }
            Page::Layout => {
                ScrollArea::vertical().show(ui, |ui| self.layout(ui));
            }
            Page::Painting => self.painting(ui),
            Page::Editor => self.editor(ui),
        });
        egui::Window::new("O programie").open(&mut self.about).collapsible(false).centered().show(ctx, |ui| {
            ui.label(RichText::new("egui na KosixOS").heading());
            ui.label("API egui narysowane bezpośrednio przez vise.");
            ui.label("Motyw, akcent i czcionki pochodzą z systemu.");
        });
        let mut progress = self.progress;
        egui::Window::new("Ustawienia").open(&mut self.settings).default_pos(pos2(420.0, 120.0)).show(ctx, |ui| {
            ui.add(egui::Slider::new(&mut progress, 0.0..=1.0).text("postęp"));
            ui.label("Okno można przesuwać, zwijać i zamykać.");
        });
        self.progress = progress;
        let _ = Vec2::ZERO;
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("name", self.name.clone());
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions { viewport: eframe::ViewportBuilder::default().with_inner_size([960.0, 680.0]).with_title("Demo egui"), ..Default::default() };
    eframe::run_native("egui-demo", options, Box::new(|cc| Ok(Box::new(Demo::new(cc)))))
}
