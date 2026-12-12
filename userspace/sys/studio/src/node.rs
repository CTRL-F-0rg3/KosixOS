use alloc::vec::Vec;

use sys_theme::Theme;
use sys_widgets::icons::Icon;
use vise::Color;

use crate::host::Host;
use crate::style::Style;
use crate::value::Value;

pub type ExprId = u16;
pub type HandlerId = u16;
pub type VarId = u16;

pub const NORMAL: usize = 0;
pub const HOVER: usize = 1;
pub const ACTIVE: usize = 2;
pub const CHECKED: usize = 3;
pub const CHECKED_HOVER: usize = 4;

pub trait Script {
    fn init(&mut self, h: &mut Host);
    fn eval(&mut self, expr: ExprId, h: &mut Host, scope: &[Value]) -> Value;
    fn run(&mut self, handler: HandlerId, h: &mut Host, scope: &[Value]);
    fn get(&self, var: VarId) -> Value;
    fn set(&mut self, var: VarId, value: Value);
}

#[derive(Clone, Copy, Debug)]
pub enum Part {
    Lit(&'static str),
    Expr(ExprId, &'static str),
}

#[derive(Clone, Copy, Debug)]
pub enum IconSrc {
    Named(Icon),
    Expr(ExprId),
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Box,
    Text(&'static [Part]),
    Icon(IconSrc),
    Image(&'static str),
    Toggle(VarId),
    Slider { var: VarId, min: i32, max: i32 },
    Progress { value: ExprId, max: i32 },
    Input { var: VarId, placeholder: &'static str, submit: Option<HandlerId> },
    Each(ExprId),
}

pub struct Node {
    pub kind: Kind,
    pub styles: [u16; 5],
    pub inherit_state: bool,
    pub children: Vec<Node>,
    pub click: Option<HandlerId>,
    pub right_click: Option<HandlerId>,
    pub change: Option<HandlerId>,
    pub show: Option<ExprId>,
    pub checked: Option<ExprId>,
    pub tooltip: Option<&'static [Part]>,
    pub uid: u32,
}

impl Node {
    pub fn new(kind: Kind, styles: [u16; 5]) -> Node {
        Node { kind, styles, inherit_state: false, children: Vec::new(), click: None, right_click: None, change: None, show: None, checked: None, tooltip: None, uid: 0 }
    }

    pub fn child(mut self, node: Node) -> Node {
        self.children.push(node);
        self
    }

    pub fn on_click(mut self, h: HandlerId) -> Node {
        self.click = Some(h);
        self
    }

    pub fn on_right_click(mut self, h: HandlerId) -> Node {
        self.right_click = Some(h);
        self
    }

    pub fn on_change(mut self, h: HandlerId) -> Node {
        self.change = Some(h);
        self
    }

    pub fn show_if(mut self, e: ExprId) -> Node {
        self.show = Some(e);
        self
    }

    pub fn checked_if(mut self, e: ExprId) -> Node {
        self.checked = Some(e);
        self
    }

    pub fn tooltip(mut self, parts: &'static [Part]) -> Node {
        self.tooltip = Some(parts);
        self
    }

    pub fn follow_parent(mut self) -> Node {
        self.inherit_state = true;
        self
    }

    pub fn interactive(&self) -> bool {
        self.click.is_some() || self.right_click.is_some()
    }

    pub(crate) fn number(&mut self, next: &mut u32) {
        self.uid = *next;
        *next += 1;
        for c in self.children.iter_mut() {
            c.number(next);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DockSpec {
    pub edge: &'static str,
    pub tile: i32,
    pub magnify: i32,
    pub margin: i32,
    pub autohide: bool,
    pub launcher: bool,
    pub indicator: Option<Color>,
    pub pinned: &'static [&'static str],
}

#[derive(Clone, Copy, Debug)]
pub enum LayerKind {
    Static,
    Popup { name: &'static str, autoclose: bool },
    Dock(DockSpec),
    Launcher,
    Toasts,
}

pub struct Layer {
    pub node: Node,
    pub kind: LayerKind,
    pub reserve: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ThemeVars {
    pub background: Option<Color>,
    pub surface: Option<Color>,
    pub surface_alt: Option<Color>,
    pub glass: Option<Color>,
    pub border: Option<Color>,
    pub hover: Option<Color>,
    pub pressed: Option<Color>,
    pub text: Option<Color>,
    pub text_dim: Option<Color>,
    pub accent: Option<Color>,
    pub on_accent: Option<Color>,
    pub danger: Option<Color>,
    pub shadow: Option<Color>,
    pub radius: Option<i32>,
    pub radius_small: Option<i32>,
    pub font: Option<u16>,
    pub font_small: Option<u16>,
    pub font_title: Option<u16>,
    pub blur: Option<u8>,
    pub animations: Option<bool>,
    pub buttons_right: Option<bool>,
}

impl ThemeVars {
    pub fn theme(&self, dark: bool, accent: Option<Color>) -> Theme {
        let mut t = if dark { Theme::dark() } else { Theme::light() };
        let p = &mut t.palette;
        let pairs = [
            (&mut p.background, self.background),
            (&mut p.surface, self.surface),
            (&mut p.surface_alt, self.surface_alt),
            (&mut p.glass, self.glass),
            (&mut p.border, self.border),
            (&mut p.hover, self.hover),
            (&mut p.pressed, self.pressed),
            (&mut p.text, self.text),
            (&mut p.text_dim, self.text_dim),
            (&mut p.on_accent, self.on_accent),
            (&mut p.danger, self.danger),
            (&mut p.shadow, self.shadow),
        ];
        for (slot, value) in pairs {
            if let Some(v) = value {
                *slot = v;
            }
        }
        if let Some(a) = accent.or(self.accent) {
            p.accent = a;
        }
        let m = &mut t.metrics;
        m.radius = self.radius.unwrap_or(m.radius);
        m.radius_small = self.radius_small.unwrap_or(m.radius_small);
        m.font = self.font.unwrap_or(m.font);
        m.font_small = self.font_small.unwrap_or(m.font_small);
        m.font_title = self.font_title.unwrap_or(m.font_title);
        m.blur = self.blur.unwrap_or(m.blur);
        t.animations = self.animations.unwrap_or(t.animations);
        t.buttons_right = self.buttons_right.unwrap_or(t.buttons_right);
        t
    }
}

pub struct Events {
    pub start: Option<HandlerId>,
    pub windows: Option<HandlerId>,
    pub super_key: Option<HandlerId>,
    pub timers: &'static [(u64, HandlerId)],
    pub binds: &'static [(u8, u16, HandlerId)],
}

pub struct Spec {
    pub name: &'static str,
    pub wallpaper: &'static str,
    pub fit: &'static str,
    pub dark: bool,
    pub workspaces: usize,
    pub utc_offset_min: i32,
    pub theme: [ThemeVars; 2],
    pub window: [Option<wire::WindowLook>; 2],
    pub styles: [&'static [Style]; 2],
    pub layers: Vec<Layer>,
    pub events: Events,
}
