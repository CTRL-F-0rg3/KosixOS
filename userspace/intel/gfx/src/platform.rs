//! Intel GPUs by PCI device ID: name, architecture family, how many display
//! pipes, integrated or discrete.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Ironlake,
    SandyBridge,
    IvyBridge,
    Haswell,
    ValleyView,
    Broadwell,
    CherryView,
    Gen9,
    Gen9Lp,
    IceLake,
    Gen12,
    Dg1,
    Dg2,
    MeteorLake,
    LunarLake,
    Battlemage,
}

#[derive(Clone, Copy, Debug)]
pub struct Platform {
    pub name: &'static str,
    pub family: Family,
    pub generation: u8,
    pub pipes: usize,
    pub discrete: bool,
}

impl Platform {
    /// Display planes before Gen9 (DSPCNTR, stride in bytes); universal
    /// planes after (PLANE_CTL, stride in 64-byte units).
    pub fn universal_planes(&self) -> bool {
        self.generation >= 9
    }

    /// Valley View and Cherry View keep the display block at 0x180000.
    pub fn display_base(&self) -> usize {
        match self.family {
            Family::ValleyView | Family::CherryView => 0x18_0000,
            _ => 0,
        }
    }
}

use Family::*;

const TABLE: &[(u16, u16, &str, Family, u8, usize, bool)] = &[
    (0x0042, 0x0046, "Ironlake", Ironlake, 5, 2, false),
    (0x0102, 0x0126, "Sandy Bridge", SandyBridge, 6, 2, false),
    (0x0152, 0x016A, "Ivy Bridge", IvyBridge, 7, 3, false),
    (0x0400, 0x04FF, "Haswell", Haswell, 7, 3, false),
    (0x0A00, 0x0A2F, "Haswell ULT", Haswell, 7, 3, false),
    (0x0C00, 0x0CFF, "Haswell", Haswell, 7, 3, false),
    (0x0D00, 0x0DFF, "Haswell (Crystal Well)", Haswell, 7, 3, false),
    (0x0F30, 0x0F33, "Bay Trail", ValleyView, 7, 2, false),
    (0x1600, 0x163F, "Broadwell", Broadwell, 8, 3, false),
    (0x22B0, 0x22B3, "Cherry View", CherryView, 8, 3, false),
    (0x1900, 0x193F, "Skylake", Gen9, 9, 3, false),
    (0x5A40, 0x5A8F, "Apollo Lake", Gen9Lp, 9, 3, false),
    (0x0A84, 0x0A84, "Apollo Lake", Gen9Lp, 9, 3, false),
    (0x1A84, 0x1A85, "Apollo Lake", Gen9Lp, 9, 3, false),
    (0x3180, 0x318F, "Gemini Lake", Gen9Lp, 9, 3, false),
    (0x5900, 0x593F, "Kaby Lake", Gen9, 9, 3, false),
    (0x3E90, 0x3EAF, "Coffee Lake", Gen9, 9, 3, false),
    (0x87C0, 0x87CF, "Amber Lake", Gen9, 9, 3, false),
    (0x9B21, 0x9BCF, "Comet Lake", Gen9, 9, 3, false),
    (0x8A50, 0x8A7F, "Ice Lake", IceLake, 11, 3, false),
    (0x4500, 0x457F, "Elkhart Lake", IceLake, 11, 3, false),
    (0x4E50, 0x4E7F, "Jasper Lake", IceLake, 11, 3, false),
    (0x9A40, 0x9AFF, "Tiger Lake", Gen12, 12, 4, false),
    (0x4C80, 0x4C9F, "Rocket Lake", Gen12, 12, 3, false),
    (0x4680, 0x46DF, "Alder Lake", Gen12, 12, 4, false),
    (0xA720, 0xA73F, "Raptor Lake-P", Gen12, 12, 4, false),
    (0xA780, 0xA7FF, "Raptor Lake", Gen12, 12, 4, false),
    (0x4905, 0x4909, "Iris Xe MAX (DG1)", Dg1, 12, 4, true),
    (0x5690, 0x56CF, "Arc A (Alchemist, DG2)", Dg2, 12, 4, true),
    (0x7D40, 0x7DFF, "Meteor Lake / Arrow Lake", MeteorLake, 14, 4, false),
    (0x6420, 0x64BF, "Lunar Lake", LunarLake, 20, 3, false),
    (0xE200, 0xE2FF, "Arc B (Battlemage)", Battlemage, 20, 4, true),
];

pub fn identify(device: u16) -> Option<Platform> {
    TABLE
        .iter()
        .find(|t| (t.0..=t.1).contains(&device))
        .map(|t| Platform { name: t.2, family: t.3, generation: t.4, pipes: t.5, discrete: t.6 })
}
