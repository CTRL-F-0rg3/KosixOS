use vise::{Color, palette};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    pub sky_top: Color,
    pub sky_mid: Color,
    pub sky_bottom: Color,
    pub aurora_a: Color,
    pub aurora_b: Color,
    pub moon: Color,
    pub hills_far: Color,
    pub hills_near: Color,
    pub water: Color,
    pub glass: Color,
    pub panel: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub shadow: Color,
    pub close: Color,
    pub minimize: Color,
    pub maximize: Color,
    pub folder_back: Color,
    pub folder_front: Color,
    pub terminal_bg: Color,
}

palette! {
    pub AMETYST: Palette {
        id: "ametyst";
        name: "Ametyst Glass";
        dark: true;
        sky_top: #120A2E;
        sky_mid: #2A1660;
        sky_bottom: "#0b0618";
        aurora_a: #8B5CF6;
        aurora_b: #E040FB;
        moon: #F5EDFF;
        hills_far: #1E1245;
        hills_near: #110A2A;
        water: #160D36;
        glass: #221640;
        panel: #170F30;
        surface: #FFFFFF12;
        surface_hover: #FFFFFF1F;
        border: #FFFFFF26;
        text: #F4EEFF;
        text_dim: #C9BDEB;
        text_faint: #8F82B5;
        accent: #8B5CF6;
        shadow: "#0a0418";
        close: #FF6B8B;
        minimize: #FFC861;
        maximize: #7BE0B0;
        folder_back: #6D4BD8;
        folder_front: #A78BFA;
        terminal_bg: "#0d0820";
    }

    pub ZORZA: Palette {
        id: "zorza";
        name: "Zorza Polarna";
        dark: true;
        sky_top: #03111C;
        sky_mid: #0A3346;
        sky_bottom: #020910;
        aurora_a: #34D399;
        aurora_b: #22D3EE;
        moon: #E6FFFA;
        hills_far: #0B2633;
        hills_near: #04141C;
        water: #062130;
        glass: #0E2A33;
        panel: #081C24;
        surface: #FFFFFF12;
        surface_hover: #FFFFFF1F;
        border: #FFFFFF24;
        text: #E8FFFA;
        text_dim: #A7D8D0;
        text_faint: #6B9C96;
        accent: #2DD4BF;
        shadow: #00070C;
        close: #FF7A90;
        minimize: #FFD36E;
        maximize: "#5eead4";
        folder_back: #0F8F86;
        folder_front: "#5eead4";
        terminal_bg: #03141A;
    }

    pub MGLA: Palette {
        id: "mgla";
        name: "Poranna Mgła";
        dark: false;
        sky_top: #CBBEFF;
        sky_mid: #F3D4EE;
        sky_bottom: #FFF1F7;
        aurora_a: #FFFFFF;
        aurora_b: #FBCFE8;
        moon: #FFF8E7;
        hills_far: #B6A8E8;
        hills_near: #8E7FCB;
        water: #D9CCF5;
        glass: #FBF8FF;
        panel: #FFFFFF;
        surface: #3B1D8A10;
        surface_hover: #3B1D8A1C;
        border: #3B1D8A26;
        text: #1E1533;
        text_dim: #4A3F66;
        text_faint: #8A80A6;
        accent: #7C3AED;
        shadow: #3B2A6E;
        close: #F43F5E;
        minimize: #F59E0B;
        maximize: #10B981;
        folder_back: #8B5CF6;
        folder_front: #C4B5FD;
        terminal_bg: #F5F0FF;
    }
}

pub const PALETTES: [&Palette; 3] = [&AMETYST, &ZORZA, &MGLA];

pub const ACCENTS: [Color; 6] = [
    Color::hex(0x8B5CF6),
    Color::hex(0xC084FC),
    Color::hex(0xE040FB),
    Color::hex(0xF472B6),
    Color::hex(0x6366F1),
    Color::hex(0x2DD4BF),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub palette: &'static Palette,
    pub accent: Color,
    pub opacity: u8,
    pub blur: i32,
    pub gaps: i32,
    pub radius: i32,
}

impl Theme {
    pub fn new(palette: &'static Palette) -> Self {
        Theme { palette, accent: palette.accent, opacity: 78, blur: 26, gaps: 10, radius: 14 }
    }

    pub fn index(&self) -> usize {
        PALETTES.iter().position(|p| p.id == self.palette.id).unwrap_or(0)
    }

    pub fn by_id(id: &str) -> Option<&'static Palette> {
        PALETTES.iter().copied().find(|p| p.id.eq_ignore_ascii_case(id) || p.name.eq_ignore_ascii_case(id))
    }

    pub fn window_glass(&self) -> Color {
        self.palette.glass.with_alpha((self.opacity as u32 * 255 / 100) as u8)
    }

    pub fn panel_glass(&self) -> Color {
        let a = (self.opacity as u32 * 255 / 100).saturating_sub(30).max(90);
        self.palette.panel.with_alpha(a as u8)
    }

    pub fn dock_glass(&self) -> Color {
        let a = (self.opacity as u32 * 255 / 100).saturating_sub(50).max(70);
        self.palette.panel.with_alpha(a as u8)
    }

    pub fn accent_soft(&self) -> Color {
        self.accent.with_alpha(if self.palette.dark { 70 } else { 46 })
    }

    pub fn on_accent(&self) -> Color {
        if self.accent.luma() > 170 { Color::hex(0x1E1533) } else { Color::WHITE }
    }
}
