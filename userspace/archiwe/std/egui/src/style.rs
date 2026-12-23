use std::collections::BTreeMap;

use crate::color::Color32;
use crate::emath::{Vec2, vec2};
use crate::response::Response;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontFamily {
    #[default]
    Proportional,
    Monospace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontId {
    pub size: f32,
    pub family: FontFamily,
}

impl FontId {
    pub const fn new(size: f32, family: FontFamily) -> FontId {
        FontId { size, family }
    }

    pub const fn proportional(size: f32) -> FontId {
        FontId::new(size, FontFamily::Proportional)
    }

    pub const fn monospace(size: f32) -> FontId {
        FontId::new(size, FontFamily::Monospace)
    }
}

impl Default for FontId {
    fn default() -> FontId {
        FontId::proportional(14.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextStyle {
    Small,
    Body,
    Monospace,
    Button,
    Heading,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color32,
}

impl Stroke {
    pub const NONE: Stroke = Stroke { width: 0.0, color: Color32::TRANSPARENT };

    pub fn new(width: f32, color: impl Into<Color32>) -> Stroke {
        Stroke { width, color: color.into() }
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.color.a() == 0
    }
}

impl<C: Into<Color32>> From<(f32, C)> for Stroke {
    fn from((width, color): (f32, C)) -> Stroke {
        Stroke::new(width, color)
    }
}

/// Corner radii in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CornerRadius {
    pub nw: f32,
    pub ne: f32,
    pub sw: f32,
    pub se: f32,
}

pub type Rounding = CornerRadius;

impl CornerRadius {
    pub const ZERO: CornerRadius = CornerRadius::same(0.0);

    pub const fn same(r: f32) -> CornerRadius {
        CornerRadius { nw: r, ne: r, sw: r, se: r }
    }

    pub fn at_least(self, r: f32) -> CornerRadius {
        CornerRadius { nw: self.nw.max(r), ne: self.ne.max(r), sw: self.sw.max(r), se: self.se.max(r) }
    }

    pub fn at_most(self, r: f32) -> CornerRadius {
        CornerRadius { nw: self.nw.min(r), ne: self.ne.min(r), sw: self.sw.min(r), se: self.se.min(r) }
    }

    pub fn is_same(&self) -> bool {
        self.nw == self.ne && self.nw == self.sw && self.nw == self.se
    }

    pub(crate) fn to_vise(self) -> vise::Radii {
        let r = |v: f32| (v.max(0.0)).round() as i32;
        vise::Radii { tl: r(self.nw), tr: r(self.ne), br: r(self.se), bl: r(self.sw) }
    }
}

impl From<f32> for CornerRadius {
    fn from(r: f32) -> CornerRadius {
        CornerRadius::same(r)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margin {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Margin {
    pub const ZERO: Margin = Margin::same(0.0);

    pub const fn same(v: f32) -> Margin {
        Margin { left: v, right: v, top: v, bottom: v }
    }

    pub const fn symmetric(x: f32, y: f32) -> Margin {
        Margin { left: x, right: x, top: y, bottom: y }
    }

    pub fn sum(&self) -> Vec2 {
        vec2(self.left + self.right, self.top + self.bottom)
    }

    pub fn left_top(&self) -> Vec2 {
        vec2(self.left, self.top)
    }

    pub fn right_bottom(&self) -> Vec2 {
        vec2(self.right, self.bottom)
    }
}

impl From<f32> for Margin {
    fn from(v: f32) -> Margin {
        Margin::same(v)
    }
}

impl From<Vec2> for Margin {
    fn from(v: Vec2) -> Margin {
        Margin::symmetric(v.x, v.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shadow {
    pub offset: Vec2,
    pub blur: f32,
    pub spread: f32,
    pub color: Color32,
}

impl Shadow {
    pub const NONE: Shadow = Shadow { offset: Vec2::ZERO, blur: 0.0, spread: 0.0, color: Color32::TRANSPARENT };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WidgetVisuals {
    pub bg_fill: Color32,
    pub weak_bg_fill: Color32,
    pub bg_stroke: Stroke,
    pub corner_radius: CornerRadius,
    pub fg_stroke: Stroke,
    pub expansion: f32,
}

impl WidgetVisuals {
    pub fn text_color(&self) -> Color32 {
        self.fg_stroke.color
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widgets {
    pub noninteractive: WidgetVisuals,
    pub inactive: WidgetVisuals,
    pub hovered: WidgetVisuals,
    pub active: WidgetVisuals,
    pub open: WidgetVisuals,
}

impl Widgets {
    pub fn style(&self, response: &Response) -> &WidgetVisuals {
        if !response.sense.interactive() || !response.enabled {
            &self.noninteractive
        } else if response.is_pointer_button_down_on() || response.has_focus() || response.clicked() {
            &self.active
        } else if response.hovered() {
            &self.hovered
        } else {
            &self.inactive
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub bg_fill: Color32,
    pub stroke: Stroke,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visuals {
    pub dark_mode: bool,
    pub override_text_color: Option<Color32>,
    pub widgets: Widgets,
    pub selection: Selection,
    pub hyperlink_color: Color32,
    pub faint_bg_color: Color32,
    pub extreme_bg_color: Color32,
    pub code_bg_color: Color32,
    pub warn_fg_color: Color32,
    pub error_fg_color: Color32,
    pub window_corner_radius: CornerRadius,
    pub window_shadow: Shadow,
    pub window_fill: Color32,
    pub window_stroke: Stroke,
    pub menu_corner_radius: CornerRadius,
    pub panel_fill: Color32,
    pub popup_shadow: Shadow,
    pub striped: bool,
    pub slider_trailing_fill: bool,
    pub text_cursor: Stroke,
    pub accent: Color32,
    /// Opacity of the window background; below 255 the compositor blurs what is behind.
    pub window_alpha: u8,
    pub animations: bool,
}

fn widget(bg: Color32, weak: Color32, stroke: Stroke, fg: Color32, radius: f32) -> WidgetVisuals {
    WidgetVisuals { bg_fill: bg, weak_bg_fill: weak, bg_stroke: stroke, corner_radius: CornerRadius::same(radius), fg_stroke: Stroke::new(1.0, fg), expansion: 0.0 }
}

impl Visuals {
    pub fn dark() -> Visuals {
        Visuals::kosix(&sys_theme::Theme::dark())
    }

    pub fn light() -> Visuals {
        Visuals::kosix(&sys_theme::Theme::light())
    }

    /// Visuals that match a KosixOS theme: palette, accent, radii and animations.
    pub fn kosix(theme: &sys_theme::Theme) -> Visuals {
        let p = theme.palette;
        let m = theme.metrics;
        let c = |c: vise::Color| Color32::from(c);
        let small = m.radius_small as f32;
        let border = Stroke::new(1.0, c(p.border));
        let shadow = if theme.shadows {
            Shadow { offset: vec2(0.0, 8.0), blur: 24.0, spread: 0.0, color: c(p.shadow) }
        } else {
            Shadow::NONE
        };
        Visuals {
            dark_mode: theme.dark,
            override_text_color: None,
            widgets: Widgets {
                noninteractive: widget(c(p.surface), c(p.surface), border, c(p.text_dim), small),
                inactive: widget(c(p.surface), c(p.surface), border, c(p.text), small),
                hovered: widget(c(p.hover), c(p.hover), Stroke::new(1.0, c(p.accent).gamma_multiply(0.6)), c(p.text), small),
                active: widget(c(p.pressed), c(p.pressed), Stroke::new(1.0, c(p.accent)), c(p.text), small),
                open: widget(c(p.surface_alt), c(p.surface_alt), border, c(p.text), small),
            },
            selection: Selection { bg_fill: c(p.accent).gamma_multiply(0.35), stroke: Stroke::new(1.0, c(p.accent)) },
            hyperlink_color: c(p.accent.lighten(if theme.dark { 60 } else { 0 })),
            faint_bg_color: c(p.surface).gamma_multiply(0.5),
            extreme_bg_color: c(if theme.dark { p.background.darken(40) } else { vise::Color::WHITE }),
            code_bg_color: c(p.surface_alt),
            warn_fg_color: c(p.warning),
            error_fg_color: c(p.danger),
            window_corner_radius: CornerRadius::same(m.radius as f32),
            window_shadow: shadow,
            window_fill: c(p.surface_alt),
            window_stroke: border,
            menu_corner_radius: CornerRadius::same(small + 2.0),
            panel_fill: c(p.background),
            popup_shadow: Shadow { offset: vec2(0.0, 4.0), blur: if theme.shadows { 16.0 } else { 0.0 }, ..shadow },
            striped: false,
            slider_trailing_fill: true,
            text_cursor: Stroke::new(2.0, c(p.accent)),
            accent: c(p.accent),
            window_alpha: theme.app_alpha,
            animations: theme.animations,
        }
    }

    pub fn text_color(&self) -> Color32 {
        self.override_text_color.unwrap_or(self.widgets.inactive.fg_stroke.color)
    }

    pub fn weak_text_color(&self) -> Color32 {
        self.widgets.noninteractive.fg_stroke.color
    }

    pub fn strong_text_color(&self) -> Color32 {
        self.text_color().lerp_to_gamma(if self.dark_mode { Color32::WHITE } else { Color32::BLACK }, 0.5)
    }

    pub fn window_fill(&self) -> Color32 {
        self.window_fill
    }

    pub fn extreme_bg_color(&self) -> Color32 {
        self.extreme_bg_color
    }

    pub fn gray_out(&self, color: Color32) -> Color32 {
        color.gamma_multiply(0.45)
    }
}

impl Default for Visuals {
    fn default() -> Visuals {
        Visuals::dark()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollStyle {
    pub bar_width: f32,
    pub bar_inner_margin: f32,
    pub bar_outer_margin: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spacing {
    pub item_spacing: Vec2,
    pub window_margin: Margin,
    pub menu_margin: Margin,
    pub button_padding: Vec2,
    pub indent: f32,
    pub interact_size: Vec2,
    pub slider_width: f32,
    pub combo_width: f32,
    pub text_edit_width: f32,
    pub icon_width: f32,
    pub icon_spacing: f32,
    pub tooltip_width: f32,
    pub menu_width: f32,
    pub combo_height: f32,
    pub scroll: ScrollStyle,
}

impl Spacing {
    pub fn kosix(theme: &sys_theme::Theme) -> Spacing {
        let m = theme.metrics;
        let gap = m.spacing as f32;
        Spacing {
            item_spacing: vec2(gap, gap * 0.75),
            window_margin: Margin::same(m.padding as f32),
            menu_margin: Margin::same(6.0),
            button_padding: vec2(m.padding as f32, 4.0),
            indent: 20.0,
            interact_size: vec2(40.0, (m.control_height - 4).max(20) as f32),
            slider_width: 160.0,
            combo_width: 160.0,
            text_edit_width: 260.0,
            icon_width: 18.0,
            icon_spacing: 6.0,
            tooltip_width: 420.0,
            menu_width: 200.0,
            combo_height: 240.0,
            scroll: ScrollStyle { bar_width: 8.0, bar_inner_margin: 3.0, bar_outer_margin: 2.0 },
        }
    }
}

impl Default for Spacing {
    fn default() -> Spacing {
        Spacing::kosix(&sys_theme::Theme::dark())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub override_text_style: Option<TextStyle>,
    pub override_font_id: Option<FontId>,
    pub text_styles: BTreeMap<TextStyle, FontId>,
    pub spacing: Spacing,
    pub visuals: Visuals,
    pub animation_time: f32,
    pub wrap: Option<bool>,
}

impl Style {
    pub fn kosix(theme: &sys_theme::Theme) -> Style {
        let m = theme.metrics;
        let mut text_styles = BTreeMap::new();
        text_styles.insert(TextStyle::Small, FontId::proportional(m.font_small as f32));
        text_styles.insert(TextStyle::Body, FontId::proportional(m.font as f32));
        text_styles.insert(TextStyle::Button, FontId::proportional(m.font as f32));
        text_styles.insert(TextStyle::Monospace, FontId::monospace(m.font as f32 - 1.0));
        text_styles.insert(TextStyle::Heading, FontId::proportional(m.font_title as f32 + 2.0));
        Style {
            override_text_style: None,
            override_font_id: None,
            text_styles,
            spacing: Spacing::kosix(theme),
            visuals: Visuals::kosix(theme),
            animation_time: if theme.animations { 0.12 } else { 0.0 },
            wrap: None,
        }
    }

    pub fn font_id(&self, style: TextStyle) -> FontId {
        self.text_styles.get(&style).copied().unwrap_or_default()
    }

    pub fn body_font(&self) -> FontId {
        self.override_font_id.unwrap_or_else(|| self.font_id(self.override_text_style.unwrap_or(TextStyle::Body)))
    }
}

impl Default for Style {
    fn default() -> Style {
        Style::kosix(&sys_theme::Theme::dark())
    }
}
