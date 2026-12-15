#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Gen(pub u8);

pub struct Platform {
    pub name: &'static str,
    pub generation: Gen,
    pub pipes: usize,
}

const TABLE: [(u16, u16, &str, u8, usize); 24] = [
    (0x0042, 0x0046, "Ironlake", 5, 2),
    (0x0102, 0x0126, "Sandy Bridge", 6, 2),
    (0x0152, 0x016A, "Ivy Bridge", 7, 3),
    (0x0400, 0x0D2F, "Haswell", 7, 3),
    (0x0F30, 0x0F33, "Bay Trail", 7, 2),
    (0x1600, 0x163F, "Broadwell", 8, 3),
    (0x22B0, 0x22B3, "Cherry View", 8, 3),
    (0x1900, 0x193F, "Skylake", 9, 3),
    (0x5A40, 0x5A8F, "Apollo Lake", 9, 3),
    (0x3180, 0x318F, "Gemini Lake", 9, 3),
    (0x5900, 0x593F, "Kaby Lake", 9, 3),
    (0x3E90, 0x3EAF, "Coffee Lake", 9, 3),
    (0x87C0, 0x87CF, "Amber Lake", 9, 3),
    (0x9B21, 0x9BCF, "Comet Lake", 9, 3),
    (0x8A50, 0x8A7F, "Ice Lake", 11, 3),
    (0x4500, 0x457F, "Elkhart Lake", 11, 3),
    (0x4E50, 0x4E7F, "Jasper Lake", 11, 3),
    (0x9A40, 0x9AFF, "Tiger Lake", 12, 4),
    (0x4C80, 0x4C9F, "Rocket Lake", 12, 3),
    (0x4680, 0x46DF, "Alder Lake", 12, 4),
    (0xA780, 0xA7AF, "Raptor Lake", 12, 4),
    (0x5690, 0x56CF, "Arc (DG2)", 12, 4),
    (0x7D40, 0x7DFF, "Meteor Lake", 14, 4),
    (0x6420, 0x64BF, "Lunar Lake", 20, 3),
];

pub fn identify(device: u16) -> Option<Platform> {
    TABLE.iter().find(|t| (t.0..=t.1).contains(&device)).map(|t| Platform { name: t.2, generation: Gen(t.3), pipes: t.4 })
}
