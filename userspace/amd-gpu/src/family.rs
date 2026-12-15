pub struct Family {
    pub name: &'static str,
    pub arch: &'static str,
}

const TABLE: [(u16, u16, &str, &str); 22] = [
    (0x6600, 0x666F, "Oland/Hainan", "GCN 1"),
    (0x6780, 0x679F, "Tahiti", "GCN 1"),
    (0x6640, 0x665F, "Bonaire", "GCN 2"),
    (0x67A0, 0x67BF, "Hawaii", "GCN 2"),
    (0x6920, 0x693F, "Tonga", "GCN 3"),
    (0x7300, 0x730F, "Fiji", "GCN 3"),
    (0x67C0, 0x67FF, "Polaris 10/11", "GCN 4"),
    (0x6980, 0x699F, "Polaris 12", "GCN 4"),
    (0x6860, 0x687F, "Vega 10", "GCN 5"),
    (0x66A0, 0x66AF, "Vega 20", "GCN 5"),
    (0x15D8, 0x15DD, "Raven/Picasso", "GCN 5"),
    (0x1636, 0x1638, "Renoir/Cezanne", "GCN 5"),
    (0x164C, 0x164C, "Lucienne", "GCN 5"),
    (0x7310, 0x731F, "Navi 10", "RDNA 1"),
    (0x7340, 0x734F, "Navi 14", "RDNA 1"),
    (0x73A0, 0x73BF, "Navi 21", "RDNA 2"),
    (0x73C0, 0x73DF, "Navi 22", "RDNA 2"),
    (0x73E0, 0x73FF, "Navi 23", "RDNA 2"),
    (0x163F, 0x163F, "Van Gogh", "RDNA 2"),
    (0x1680, 0x1681, "Rembrandt", "RDNA 2"),
    (0x7440, 0x745F, "Navi 31", "RDNA 3"),
    (0x7470, 0x748F, "Navi 32/33", "RDNA 3"),
];

pub fn identify(device: u16) -> Option<Family> {
    TABLE.iter().find(|t| (t.0..=t.1).contains(&device)).map(|t| Family { name: t.2, arch: t.3 })
}
