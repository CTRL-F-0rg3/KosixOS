#![no_std]

extern crate alloc;

pub mod builtins;
pub mod frame;
pub mod host;
pub mod node;
pub mod shell;
pub mod style;
pub mod value;

static REGULAR: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Medium.ttf");
static BOLD: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");

pub fn install_fonts() {
    vise::text::install(REGULAR, MEDIUM, BOLD);
    vise::text::install_fallback(rt::i18n::cjk_font);
}

pub mod prelude {
    pub use crate::builtins;
    pub use crate::host::{self as api, Host};
    pub use crate::node::{DockSpec, Events, ExprId, HandlerId, IconSrc, Kind, Layer, LayerKind, Node, Part, Script, Spec, ThemeVars, VarId};
    pub use crate::shell::start;
    pub use crate::style::{AUTO_BOTTOM, AUTO_LEFT, AUTO_RIGHT, AUTO_TOP, Dir, Items, Justify, Len, Style};
    pub use crate::value::Value;
    pub use alloc::string::String;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
    pub use sys_widgets::icons::Icon;
    pub use sys_widgets::{BoxStyle, Fill, Shadow};
    pub use vise::text::{Align, Weight};
    pub use vise::{Color, Paint, Radii};
    pub use wire::WindowLook;
}
