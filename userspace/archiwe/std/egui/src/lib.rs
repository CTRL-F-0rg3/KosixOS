//! egui for KosixOS: the immediate mode API of egui, drawn directly with vise.
//!
//! Differences from upstream egui are listed in `man egui`.

mod color;
pub mod containers;
mod context;
pub mod emath;
mod id;
mod input;
pub mod layout;
mod memory;
pub mod render;
mod response;
pub mod shape;
pub mod style;
pub mod text;
mod texture;
mod ui;
pub mod widgets;

pub use color::{Color32, Hsva};
pub use vise;
pub use containers::menu;
pub use containers::popup;
pub use containers::*;
pub use context::{Context, CursorIcon, FullOutput, OpenUrl, PlatformOutput, ViewportCommand};
pub use emath::{Align, Align2, Numeric, Pos2, Rangef, Rect, Vec2, lerp, pos2, remap, remap_clamp, vec2};
pub use id::{Id, LayerId, Order};
pub use input::{Event, InputState, Key, KeyboardShortcut, Modifiers, MouseWheelUnit, PointerButton, PointerState, RawInput};
pub use layout::{Direction, Layout};
pub use memory::{AreaState, IdTypeMap, Memory};
pub use response::{InnerResponse, Response, Sense};
pub use shape::{ClippedShape, Icon, Painter, Shape, ShapeIdx};
pub use style::{CornerRadius, FontFamily, FontId, Margin, Rounding, Shadow, Spacing, Stroke, Style, TextStyle, Visuals, WidgetVisuals};
pub use text::{Galley, RichText, TextFormat, WidgetText};
pub use texture::{ColorImage, TextureFilter, TextureHandle, TextureId, TextureOptions};
pub use ui::{TextWrapMode, Ui, Widget};
pub use widgets::{Button, Checkbox, DragValue, Hyperlink, IconWidget, Image, ImageButton, ImageSource, Label, Link, ProgressBar, RadioButton, SelectableLabel, Separator, SizedTexture, Slider, Spinner, TextBuffer, TextEdit};

pub mod text_edit {
    pub use crate::widgets::{CCursor, CCursorRange, TextCursorState, TextEditOutput, TextEditState};
}

pub mod text_selection {
    pub use crate::widgets::{CCursor, CCursorRange};
}

pub mod color_picker {
    pub use crate::widgets::color_picker::{color_edit_button_srgba, color_picker_color32, show_color};
}

pub mod collapsing_header {
    pub use crate::containers::{CollapsingHeader, CollapsingResponse};
}

pub mod epaint {
    pub use crate::color::Color32;
    pub use crate::shape::{ClippedShape, Shape};
    pub use crate::style::{CornerRadius, Margin, Shadow, Stroke};
    pub use crate::text::Galley;
}

pub mod ecolor {
    pub use crate::color::{Color32, Hsva};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AboveOrBelow {
    Above,
    Below,
}

/// `egui::warn_if_debug_build` is a no-op: KosixOS builds are always release.
pub fn warn_if_debug_build(_ui: &mut Ui) {}

pub mod special_emojis {}

/// Version of the KosixOS egui API (mirrors upstream egui 0.29).
pub const API_VERSION: &str = "0.29-kosix";
