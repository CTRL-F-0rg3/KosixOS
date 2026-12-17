//! Immediate mode widgets drawn with vise: [`Ui`] (buttons, switches,
//! sliders, text fields, lists), layout helpers, menus, the application
//! grid and the system [`Icon`] set.

#![no_std]

extern crate alloc;

pub mod anim;
pub mod app;
pub mod grid;
pub mod icons;
pub mod input;
pub mod layout;
pub mod menu;
pub mod style;
pub mod ui;

pub use anim::Tween;
pub use grid::{AppGrid, GridResult};
pub use icons::{Icon, draw_icon, icon_by_name};
pub use input::Input;
pub use layout::{Column, Row};
pub use menu::{Menu, MenuItem, MenuResult};
pub use style::{BoxStyle, Fill, Shadow};
pub use ui::{Id, Response, TextEdit, Ui, UiState, child, id};
