use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use sys_widgets::icons::{Icon, draw_icon, icon_by_name};
use sys_widgets::{BoxStyle, Fill, TextEdit, Ui};
use vise::text::{self, Align};
use vise::{Color, Image, Rect};

use crate::host::Host;
use crate::node::{ACTIVE, CHECKED, CHECKED_HOVER, HOVER, HandlerId, IconSrc, Kind, NORMAL, Node, Part, Script, VarId};
use crate::style::{AUTO_BOTTOM, AUTO_LEFT, AUTO_RIGHT, AUTO_TOP, Dir, Inherited, Items, Justify, Len, Style};
use crate::value::Value;

pub struct Frame<'n> {
    pub node: &'n Node,
    pub key: u64,
    pub scope: Vec<Value>,
    pub text: String,
    pub tooltip: Option<String>,
    pub icon: Option<Icon>,
    pub progress: i32,
    pub style_index: u16,
    pub style: &'static Style,
    pub font: Inherited,
    pub children: Vec<Frame<'n>>,
    pub rect: Rect,
    pub size: (i32, i32),
}

pub enum Effect {
    Run(HandlerId, Vec<Value>),
    Set(VarId, Value),
}

#[derive(Default)]
pub struct Motion {
    last: BTreeMap<u64, u16>,
    running: BTreeMap<u64, (u16, u64)>,
}

impl Motion {
    fn observe(&mut self, key: u64, index: u16, duration: u16, now: u64) {
        let previous = self.last.insert(key, index);
        match previous {
            Some(from) if from != index && duration > 0 => {
                self.running.insert(key, (from, now));
            }
            _ => {}
        }
    }

    fn progress(&self, key: u64, duration: u16, now: u64) -> Option<(u16, u8)> {
        let &(from, start) = self.running.get(&key)?;
        let elapsed = now.saturating_sub(start);
        if duration == 0 || elapsed >= duration as u64 {
            return None;
        }
        Some((from, (elapsed * 255 / duration as u64) as u8))
    }

    pub fn animating(&mut self, styles: &[Style], now: u64) -> bool {
        let last = &self.last;
        self.running.retain(|key, (_, start)| {
            let duration = last.get(key).map_or(0, |&i| styles[i as usize].transition);
            now.saturating_sub(*start) < duration as u64
        });
        !self.running.is_empty()
    }
}

pub struct Ctx<'a> {
    pub script: &'a mut dyn Script,
    pub host: &'a mut Host,
    pub styles: &'static [Style],
    pub hovered: &'a [u64],
    pub pressed: Option<u64>,
    pub motion: &'a mut Motion,
}

pub fn mix(a: u64, b: u64) -> u64 {
    (a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15)).rotate_left(23).wrapping_mul(0xBF58_476D_1CE4_E5B9)
}

pub fn eval_text(parts: &[Part], ctx: &mut Ctx, scope: &[Value]) -> String {
    let mut s = String::new();
    for p in parts {
        match *p {
            Part::Lit(t) => s.push_str(rt::i18n::tr(t)),
            Part::Expr(e, spec) => s.push_str(&ctx.script.eval(e, ctx.host, scope).format(spec)),
        }
    }
    s
}

pub fn build<'n>(node: &'n Node, ctx: &mut Ctx, scope: &mut Vec<Value>, parent: (u64, bool, bool), font: Inherited, out: &mut Vec<Frame<'n>>) {
    if let Kind::Each(list) = node.kind {
        let items = ctx.script.eval(list, ctx.host, scope).iter();
        for (i, item) in items.into_iter().enumerate() {
            scope.push(item);
            let key = mix(mix(parent.0, node.uid as u64), i as u64 + 1);
            for child in &node.children {
                build(child, ctx, scope, (key, parent.1, parent.2), font, out);
            }
            scope.pop();
        }
        return;
    }
    if let Some(e) = node.show
        && !ctx.script.eval(e, ctx.host, scope).truthy()
    {
        return;
    }
    let key = mix(parent.0, node.uid as u64);
    let (hover, active) = if node.inherit_state {
        (parent.1, parent.2)
    } else {
        let hover = ctx.hovered.contains(&key);
        (hover, hover && ctx.pressed == Some(key))
    };
    let checked = node.checked.is_some_and(|e| ctx.script.eval(e, ctx.host, scope).truthy());
    let slot = match (checked, hover, active) {
        (true, true, _) => CHECKED_HOVER,
        (true, false, _) => CHECKED,
        (false, _, true) => ACTIVE,
        (false, true, false) => HOVER,
        _ => NORMAL,
    };
    let style_index = node.styles[slot];
    let style = &ctx.styles[style_index as usize];
    if !style.visible {
        return;
    }
    ctx.motion.observe(key, style_index, style.transition, ctx.host.now);
    let font = font.apply(style);
    let mut frame = Frame {
        node,
        key,
        scope: scope.clone(),
        text: String::new(),
        tooltip: None,
        icon: None,
        progress: 0,
        style_index,
        style,
        font,
        children: Vec::new(),
        rect: Rect::default(),
        size: (0, 0),
    };
    frame.tooltip = node.tooltip.map(|parts| eval_text(parts, ctx, scope));
    match node.kind {
        Kind::Text(parts) => frame.text = eval_text(parts, ctx, scope),
        Kind::Icon(IconSrc::Named(icon)) => frame.icon = Some(icon),
        Kind::Icon(IconSrc::Expr(e)) => frame.icon = icon_by_name(&ctx.script.eval(e, ctx.host, scope).to_str()),
        Kind::Progress { value, .. } => frame.progress = ctx.script.eval(value, ctx.host, scope).as_int() as i32,
        _ => {}
    }
    for child in &node.children {
        build(child, ctx, scope, (key, hover, active), font, &mut frame.children);
    }
    out.push(frame);
}

fn outer(size: i32, margins: (i32, i32)) -> i32 {
    size + margins.0 + margins.1
}

pub fn measure(f: &mut Frame) -> (i32, i32) {
    let s = f.style;
    let content = match f.node.kind {
        Kind::Text(_) => (text::measure(&f.text, f.font.font_size, f.font.weight), text::metrics(f.font.font_size, f.font.weight).height),
        _ => {
            let dir = s.dir;
            let mut main = 0;
            let mut cross = 0;
            let n = f.children.len() as i32;
            for c in f.children.iter_mut() {
                let (w, h) = measure(c);
                let (cm, cc) = if dir == Dir::Row { (w, h) } else { (h, w) };
                main += outer(cm, c.style.margin_main(dir));
                cross = cross.max(outer(cc, c.style.margin_cross(dir)));
            }
            main += s.gap * (n - 1).max(0);
            if dir == Dir::Row { (main, cross) } else { (cross, main) }
        }
    };
    let w = match s.width {
        Len::Px(v) => v,
        _ => content.0 + s.padding[1] + s.padding[3],
    };
    let h = match s.height {
        Len::Px(v) => v,
        _ => content.1 + s.padding[0] + s.padding[2],
    };
    f.size = (w, h);
    f.size
}

pub fn place_root(f: &mut Frame, screen: Rect) {
    let s = f.style;
    let (iw, ih) = measure(f);
    let w = match (s.left, s.right, s.width) {
        (Some(l), Some(r), Len::Auto) => screen.w - l.resolve(screen.w).unwrap_or(0) - r.resolve(screen.w).unwrap_or(0) - s.margin[1] - s.margin[3],
        (_, _, len) => len.resolve(screen.w).unwrap_or(iw),
    };
    let h = match (s.top, s.bottom, s.height) {
        (Some(t), Some(b), Len::Auto) => screen.h - t.resolve(screen.h).unwrap_or(0) - b.resolve(screen.h).unwrap_or(0) - s.margin[0] - s.margin[2],
        (_, _, len) => len.resolve(screen.h).unwrap_or(ih),
    };
    let x = position(s.left, s.right, s.margin[3], s.margin[1], s.margin_auto & (AUTO_LEFT | AUTO_RIGHT) == (AUTO_LEFT | AUTO_RIGHT), w, screen.w);
    let y = position(s.top, s.bottom, s.margin[0], s.margin[2], s.margin_auto & (AUTO_TOP | AUTO_BOTTOM) == (AUTO_TOP | AUTO_BOTTOM), h, screen.h);
    arrange(f, Rect::new(screen.x + x, screen.y + y, w.max(0), h.max(0)));
}

fn position(start: Option<Len>, end: Option<Len>, m_start: i32, m_end: i32, centered: bool, size: i32, total: i32) -> i32 {
    match (start.and_then(|l| l.resolve(total)), end.and_then(|l| l.resolve(total))) {
        (Some(a), Some(b)) if centered => a + (total - a - b - size) / 2,
        (Some(a), _) => a + m_start,
        (None, Some(b)) => total - b - size - m_end,
        (None, None) => m_start,
    }
}

pub fn arrange(f: &mut Frame, rect: Rect) {
    f.rect = rect;
    let s = f.style;
    let inner = Rect::new(rect.x + s.padding[3], rect.y + s.padding[0], rect.w - s.padding[1] - s.padding[3], rect.h - s.padding[0] - s.padding[2]);
    if f.children.is_empty() {
        return;
    }
    let dir = s.dir;
    let (inner_main, inner_cross) = if dir == Dir::Row { (inner.w, inner.h) } else { (inner.h, inner.w) };
    let n = f.children.len() as i32;
    let mut bases: Vec<i32> = f
        .children
        .iter()
        .map(|c| {
            if c.style.basis_zero {
                return 0;
            }
            let natural = if dir == Dir::Row { c.size.0 } else { c.size.1 };
            c.style.main_len(dir).resolve(inner_main).unwrap_or(natural)
        })
        .collect();
    let used: i32 = bases.iter().zip(f.children.iter()).map(|(b, c)| outer(*b, c.style.margin_main(dir))).sum::<i32>() + s.gap * (n - 1).max(0);
    let mut free = inner_main - used;
    let total_grow: i32 = f.children.iter().map(|c| c.style.grow).sum();
    if free > 0 && total_grow > 0 {
        let mut left = free;
        let mut grow_left = total_grow;
        for (b, c) in bases.iter_mut().zip(f.children.iter()) {
            if c.style.grow > 0 {
                let share = left * c.style.grow / grow_left;
                *b += share;
                left -= share;
                grow_left -= c.style.grow;
            }
        }
        free = 0;
    }
    let free = free.max(0);
    let (mut cursor, spacing) = match s.justify {
        Justify::Start => (0, 0),
        Justify::Center => (free / 2, 0),
        Justify::End => (free, 0),
        Justify::Between if n > 1 => (0, free / (n - 1)),
        Justify::Between => (0, 0),
        Justify::Around => (free / (2 * n), free / n),
        Justify::Evenly => (free / (n + 1), free / (n + 1)),
    };
    for (i, c) in f.children.iter_mut().enumerate() {
        let (m0, m1) = c.style.margin_main(dir);
        let (c0, c1) = c.style.margin_cross(dir);
        let natural_cross = if dir == Dir::Row { c.size.1 } else { c.size.0 };
        let cross = match c.style.cross_len(dir).resolve(inner_cross) {
            Some(v) => v,
            None if s.items == Items::Stretch => inner_cross - c0 - c1,
            None => natural_cross,
        };
        let offset = match s.items {
            Items::Center => (inner_cross - cross - c0 - c1) / 2 + c0,
            Items::End => inner_cross - cross - c1,
            _ => c0,
        };
        let main_pos = cursor + m0;
        let r = if dir == Dir::Row {
            Rect::new(inner.x + main_pos, inner.y + offset, bases[i], cross)
        } else {
            Rect::new(inner.x + offset, inner.y + main_pos, cross, bases[i])
        };
        arrange(c, r);
        cursor += bases[i] + m0 + m1 + s.gap + spacing;
    }
}

pub fn hit_path(f: &Frame, x: i32, y: i32, out: &mut Vec<u64>) {
    if !f.rect.contains(x, y) {
        return;
    }
    out.push(f.key);
    for c in &f.children {
        hit_path(c, x, y, out);
    }
}

pub fn bounds(f: &Frame) -> Rect {
    let mut r = f.rect;
    if let Some(s) = f.style.look.shadow {
        let spread = s.blur * 2 + s.dx.abs().max(s.dy.abs());
        r = r.outset(spread);
    }
    for c in &f.children {
        r = r.union(&bounds(c));
    }
    r
}

fn mix_fill(from: Fill, to: Fill, t: u8) -> Fill {
    match (from, to) {
        (Fill::Solid(a), Fill::Solid(b)) => Fill::Solid(a.mix(b, t)),
        (Fill::None, Fill::Solid(b)) => Fill::Solid(b.with_alpha(((b.a() as u32 * t as u32) / 255) as u8)),
        (Fill::Solid(a), Fill::None) => Fill::Solid(a.with_alpha(((a.a() as u32 * (255 - t as u32)) / 255) as u8)),
        (Fill::Glass(a), Fill::Glass(b)) => Fill::Glass(a.mix(b, t)),
        (_, b) => b,
    }
}

fn blended_look(from: &BoxStyle, to: &BoxStyle, t: u8) -> BoxStyle {
    BoxStyle { fill: mix_fill(from.fill, to.fill, t), border_color: from.border_color.mix(to.border_color, t), ..*to }
}

pub struct Painter<'p> {
    pub styles: &'static [Style],
    pub motion: &'p Motion,
    pub now: u64,
    pub images: &'p mut BTreeMap<(&'static str, i32, i32), Option<Image>>,
    pub effects: Vec<Effect>,
    pub get: &'p dyn Fn(VarId) -> Value,
}

impl Painter<'_> {
    pub fn draw(&mut self, f: &Frame, ui: &mut Ui) {
        let s = f.style;
        let saved_alpha = (s.opacity < 255).then(|| ui.canvas.push_alpha(s.opacity));
        let (look, color) = match self.motion.progress(f.key, s.transition, self.now) {
            Some((from, t)) => {
                let old = &self.styles[from as usize];
                let old_color = old.color.unwrap_or(f.font.color);
                (blended_look(&old.look, &s.look, t), old_color.mix(f.font.color, t))
            }
            None => (s.look, f.font.color),
        };
        look.draw(ui.canvas, f.rect);
        let content = Rect::new(f.rect.x + s.padding[3], f.rect.y + s.padding[0], f.rect.w - s.padding[1] - s.padding[3], f.rect.h - s.padding[0] - s.padding[2]);
        if f.node.interactive() {
            let r = ui.interact(f.key, f.rect);
            if r.hovered {
                ui.hand();
            }
            if r.clicked && let Some(h) = f.node.click {
                self.effects.push(Effect::Run(h, f.scope.clone()));
            }
            if r.secondary && let Some(h) = f.node.right_click {
                self.effects.push(Effect::Run(h, f.scope.clone()));
            }
        }
        let saved_clip = s.clip.then(|| ui.canvas.push_clip(f.rect));
        self.content(f, ui, content, color);
        for c in &f.children {
            self.draw(c, ui);
        }
        if let Some(clip) = saved_clip {
            ui.canvas.restore_clip(clip);
        }
        if let Some(label) = &f.tooltip
            && ui.input.inside
            && f.rect.contains(ui.input.x, ui.input.y)
        {
            ui.tooltip(f.rect, label, f.rect.y > 60);
        }
        if let Some(a) = saved_alpha {
            ui.canvas.restore_alpha(a);
        }
    }

    fn changed(&mut self, f: &Frame, var: VarId, value: Value) {
        self.effects.push(Effect::Set(var, value));
        if let Some(h) = f.node.change {
            self.effects.push(Effect::Run(h, f.scope.clone()));
        }
    }

    fn content(&mut self, f: &Frame, ui: &mut Ui, content: Rect, color: Color) {
        let font = f.font;
        match f.node.kind {
            Kind::Text(_) => {
                let width = text::measure(&f.text, font.font_size, font.weight);
                let shown = if width > content.w { text::ellipsize(&f.text, font.font_size, font.weight, content.w) } else { f.text.clone() };
                let w = text::measure(&shown, font.font_size, font.weight);
                let x = match font.align {
                    Align::Left => content.x,
                    Align::Center => content.x + (content.w - w) / 2,
                    Align::Right => content.right() - w,
                };
                ui.canvas.text(x, content.y, &shown, font.font_size, font.weight, color);
            }
            Kind::Icon(_) => {
                if let Some(icon) = f.icon {
                    draw_icon(ui.canvas, icon, content, color);
                }
            }
            Kind::Image(path) => {
                let img = self.images.entry((path, content.w, content.h)).or_insert_with(|| {
                    let source = sys_wallpaper::load(path).ok()?;
                    Some(sys_wallpaper::fit::fit(&source, content.w, content.h, sys_wallpaper::Fit::Fill, Color::TRANSPARENT))
                });
                if let Some(img) = img {
                    ui.canvas.blit(img, content.x, content.y);
                }
            }
            Kind::Toggle(var) => {
                let mut on = (self.get)(var).truthy();
                if ui.toggle(f.key, content, &mut on) {
                    self.changed(f, var, Value::Bool(on));
                }
            }
            Kind::Slider { var, min, max } => {
                let mut v = (self.get)(var).as_int() as i32;
                if ui.slider(f.key, content, &mut v, min, max) {
                    self.changed(f, var, Value::from(v));
                }
            }
            Kind::Progress { max, .. } => ui.progress(content, f.progress, max),
            Kind::Input { var, placeholder, submit } => {
                let mut text = (self.get)(var).to_str();
                match ui.text_field(f.key, content, &mut text, placeholder) {
                    TextEdit::Changed => self.changed(f, var, Value::from(text)),
                    TextEdit::Submitted => {
                        self.effects.push(Effect::Set(var, Value::from(text)));
                        if let Some(h) = submit {
                            self.effects.push(Effect::Run(h, f.scope.clone()));
                        }
                    }
                    _ => {}
                }
            }
            Kind::Box | Kind::Each(_) => {}
        }
    }
}
