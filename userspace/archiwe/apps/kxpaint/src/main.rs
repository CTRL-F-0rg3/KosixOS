#![no_std]
#![no_main]

extern crate alloc;

mod png;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use sys_app::sys_widgets::{Row, Ui, child, id};
use sys_app::vise::{Align, Canvas, Color, Image, Path, Rect, Weight};
use sys_app::{App, Control, Frame};

rt::entry!(main);

const TOOLBAR: i32 = 96;
const TOOL_ROW: i32 = 48;
const PAPER_W: i32 = 1280;
const PAPER_H: i32 = 800;
const UNDO_DEPTH: usize = 12;
const USAGE_S: u16 = 0x16;
const USAGE_Z: u16 = 0x1D;
const PALETTE: [u32; 14] = [
    0x000000, 0xFFFFFF, 0x6B7280, 0xEF4444, 0xF97316, 0xFACC15, 0x22C55E, 0x14B8A6, 0x3B82F6, 0x6366F1, 0xA855F7, 0xEC4899, 0x8B4513, 0xFF3D6E,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Brush,
    Eraser,
    Line,
    Rectangle,
    Ellipse,
    Fill,
}

const TOOLS: [(Tool, &str); 6] = [(Tool::Brush, "Pędzel"), (Tool::Eraser, "Gumka"), (Tool::Line, "Linia"), (Tool::Rectangle, "Prostokąt"), (Tool::Ellipse, "Elipsa"), (Tool::Fill, "Wypełnij")];

struct Paint {
    paper: Image,
    undo: Vec<Image>,
    tool: Tool,
    color: Color,
    size: i32,
    drag: Option<(i32, i32)>,
    last: Option<(i32, i32)>,
    view: Rect,
    status: String,
}

fn dot(canvas: &mut Canvas, x: i32, y: i32, r: i32, color: Color) {
    let d = r * 2 + 2;
    canvas.fill_path(&Path::circle(r as f32 + 1.0, r as f32 + 1.0, r as f32), x - r - 1, y - r - 1, d, d, color);
}

fn segment(canvas: &mut Canvas, (x0, y0): (i32, i32), (x1, y1): (i32, i32), r: i32, color: Color) {
    dot(canvas, x0, y0, r, color);
    dot(canvas, x1, y1, r, color);
    if (x0, y0) != (x1, y1) {
        canvas.line(x0, y0, x1, y1, r * 2, color);
    }
}

fn outline_ellipse(canvas: &mut Canvas, rect: Rect, width: i32, color: Color) {
    let (cx, cy) = (rect.x as f32 + rect.w as f32 / 2.0, rect.y as f32 + rect.h as f32 / 2.0);
    let (rx, ry) = (rect.w as f32 / 2.0, rect.h as f32 / 2.0);
    let steps = 72;
    let point = |i: i32| {
        let (s, c) = libm::sincosf(i as f32 / steps as f32 * core::f32::consts::TAU);
        ((cx + rx * c) as i32, (cy + ry * s) as i32)
    };
    for i in 0..steps {
        segment(canvas, point(i), point(i + 1), (width / 2).max(1), color);
    }
}

fn span(a: (i32, i32), b: (i32, i32)) -> Rect {
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    Rect::new(x, y, (a.0 - b.0).abs().max(1), (a.1 - b.1).abs().max(1))
}

fn flood(img: &mut Image, x: i32, y: i32, color: Color) {
    let (w, h) = (img.width, img.height);
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let target = img.pixels[(y * w + x) as usize];
    if target == color.0 {
        return;
    }
    let mut stack = vec![(x, y)];
    while let Some((x, y)) = stack.pop() {
        let row = (y * w) as usize;
        let mut left = x;
        while left > 0 && img.pixels[row + left as usize - 1] == target {
            left -= 1;
        }
        let mut right = x;
        while right + 1 < w && img.pixels[row + right as usize + 1] == target {
            right += 1;
        }
        for px in left..=right {
            img.pixels[row + px as usize] = color.0;
            for ny in [y - 1, y + 1] {
                if ny >= 0 && ny < h && img.pixels[(ny * w + px) as usize] == target {
                    stack.push((px, ny));
                }
            }
        }
    }
}

impl Paint {
    fn new() -> Paint {
        Paint {
            paper: Image::new(PAPER_W, PAPER_H, Color::WHITE.0),
            undo: Vec::new(),
            tool: Tool::Brush,
            color: Color::hex(0x6366F1),
            size: 6,
            drag: None,
            last: None,
            view: Rect::default(),
            status: String::from("Rysuj lewym przyciskiem myszy. Ctrl+Z cofa, Ctrl+S zapisuje."),
        }
    }

    fn remember(&mut self) {
        if self.undo.len() == UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.undo.push(self.paper.clone());
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.paper = prev;
        }
    }

    fn ink(&self) -> Color {
        if self.tool == Tool::Eraser { Color::WHITE } else { self.color }
    }

    fn with_paper(&mut self, f: impl FnOnce(&mut Canvas, Color, i32)) {
        let (ink, size) = (self.ink(), self.size);
        let (w, h) = (self.paper.width, self.paper.height);
        let mut canvas = Canvas::new(&mut self.paper.pixels, w, h);
        f(&mut canvas, ink, size);
    }

    fn shape(&mut self, from: (i32, i32), to: (i32, i32)) {
        let tool = self.tool;
        self.with_paper(|c, ink, size| match tool {
            Tool::Line => segment(c, from, to, (size / 2).max(1), ink),
            Tool::Rectangle => {
                let r = span(from, to);
                let half = (size / 2).max(1);
                let corners = [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())];
                for i in 0..4 {
                    segment(c, corners[i], corners[(i + 1) % 4], half, ink);
                }
            }
            Tool::Ellipse => outline_ellipse(c, span(from, to), size, ink),
            _ => {}
        });
    }

    fn save(&mut self) {
        let home = rt::env::var("HOME").unwrap_or("/tmp");
        let dir = format!("{home}/Obrazy");
        let _ = rt::fs::mkdir(&dir);
        let name = (1..1000).map(|n| format!("{dir}/rysunek-{n}.png")).find(|p| rt::fs::read(p).is_err()).unwrap_or_else(|| format!("{dir}/rysunek.png"));
        let data = png::encode(&self.paper);
        self.status = match rt::fs::write(&name, &data) {
            Ok(()) => format!("Zapisano {name} ({} KiB)", data.len() / 1024),
            Err(e) => format!("Nie można zapisać {name}: {}", e.message()),
        };
    }

    fn toolbar(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.surface);
        ui.canvas.fill_rect(Rect::new(area.x, area.bottom() - 1, area.w, 1), p.border);
        let top = Rect::new(area.x, area.y, area.w, TOOL_ROW).inset(8);
        let bottom = Rect::new(area.x, area.y + TOOL_ROW, area.w, area.h - TOOL_ROW).inset(8);
        let mut row = Row::new(top, 6);
        for (tool, name) in TOOLS {
            let r = row.next(84);
            if ui.button_with(id(name), r, name, tool == self.tool).clicked {
                self.tool = tool;
            }
        }
        if ui.button(row.from_right(84), "Zapisz") {
            self.save();
        }
        if ui.button(row.from_right(84), "Wyczyść") {
            self.remember();
            self.paper = Image::new(PAPER_W, PAPER_H, Color::WHITE.0);
        }
        if ui.button(row.from_right(70), "Cofnij") {
            self.undo();
        }
        let mut row = Row::new(bottom.inset_x(4), 8);
        for (i, &hex) in PALETTE.iter().enumerate() {
            let r = row.next(24).centered(24, 24);
            let color = Color::hex(hex);
            if ui.interact(child(id("color"), i), r).clicked {
                self.color = color;
                if self.tool == Tool::Eraser {
                    self.tool = Tool::Brush;
                }
            }
            ui.canvas.fill_rounded(r, 12, color);
            ui.canvas.stroke_rounded(r, 12, 1, p.border);
            if color == self.color {
                ui.canvas.stroke_rounded(r.inset(-3), 15, 2, p.text);
            }
        }
        row.next(16);
        let label = row.next(64);
        ui.text(label, &format!("{} px", self.size), 13, Weight::Medium, p.text, Align::Right);
        ui.slider(id("size"), row.next(160), &mut self.size, 1, 60);
    }

    fn handle_pointer(&mut self, ui: &mut Ui) {
        let input = ui.input;
        let at = (input.x - self.view.x, input.y - self.view.y);
        let inside = self.view.contains(input.x, input.y);
        if input.pressed && inside {
            self.remember();
            match self.tool {
                Tool::Fill => flood(&mut self.paper, at.0, at.1, self.color),
                Tool::Brush | Tool::Eraser => {
                    self.with_paper(|c, ink, size| dot(c, at.0, at.1, (size / 2).max(1), ink));
                    self.last = Some(at);
                }
                _ => self.drag = Some(at),
            }
        } else if input.down {
            if let Some(last) = self.last {
                self.with_paper(|c, ink, size| segment(c, last, at, (size / 2).max(1), ink));
                self.last = Some(at);
            }
        }
        if input.released {
            if let Some(from) = self.drag.take() {
                self.shape(from, at);
            }
            self.last = None;
        }
    }
}

impl App for Paint {
    fn title(&self) -> String {
        String::from("KXPaint")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
        for key in frame.keys {
            let ctrl = key.mods & sys_app::wire::MOD_CTRL != 0;
            match (ctrl, key.usage) {
                (true, USAGE_Z) => self.undo(),
                (true, USAGE_S) => self.save(),
                _ => {}
            }
        }
        self.toolbar(ui, Rect::new(area.x, area.y, area.w, TOOLBAR));
        let status_h = 26;
        let work = Rect::new(area.x, area.y + TOOLBAR, area.w, area.h - TOOLBAR - status_h);
        ui.canvas.fill_rect(work, ui.theme.palette.background.darken(20));
        self.view = Rect::new(work.x + 12, work.y + 12, (work.w - 24).min(PAPER_W), (work.h - 24).min(PAPER_H));
        self.handle_pointer(ui);
        let clip = ui.canvas.push_clip(self.view);
        ui.canvas.blit(&self.paper, self.view.x, self.view.y);
        if let Some(from) = self.drag {
            let to = (ui.input.x - self.view.x, ui.input.y - self.view.y);
            let r = span(from, to).offset(self.view.x, self.view.y);
            ui.canvas.stroke_rounded(r, 0, 1, self.color);
        }
        ui.canvas.restore_clip(clip);
        let bar = Rect::new(area.x + 12, area.bottom() - status_h, area.w - 24, status_h);
        ui.text(bar, &self.status, 12, Weight::Regular, ui.theme.palette.text_dim, Align::Left);
        if ui.input.down { Control::Redraw } else { Control::Continue }
    }
}

fn main() {
    let mut app = Paint::new();
    sys_app::run(&mut app, 1100, 720);
}
