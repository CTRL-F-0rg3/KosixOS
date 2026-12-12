use core::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    Detailed,
    Established,
    Standard,
    Cea,
    DisplayId,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Timing {
    pub active: u16,
    pub front_porch: u16,
    pub sync: u16,
    pub back_porch: u16,
    pub positive: bool,
}

impl Timing {
    pub fn total(&self) -> u32 {
        self.active as u32 + self.front_porch as u32 + self.sync as u32 + self.back_porch as u32
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    pub refresh_mhz: u32,
    pub clock_khz: u32,
    pub h: Timing,
    pub v: Timing,
    pub interlaced: bool,
    pub preferred: bool,
    pub source: Source,
    pub vic: u8,
}

impl Mode {
    pub fn simple(width: u16, height: u16, hz: u32, source: Source) -> Mode {
        Mode { width, height, refresh_mhz: hz * 1000, source, ..Mode::default() }
    }

    pub fn from_timings(clock_khz: u32, h: Timing, v: Timing, interlaced: bool, source: Source) -> Mode {
        let total = h.total() as u64 * v.total() as u64;
        let mut refresh = (clock_khz as u64 * 1_000_000).checked_div(total).unwrap_or(0) as u32;
        if interlaced {
            refresh *= 2;
        }
        let height = if interlaced { v.active * 2 } else { v.active };
        Mode { width: h.active, height, refresh_mhz: refresh, clock_khz, h, v, interlaced, preferred: false, source, vic: 0 }
    }

    pub fn same_size(&self, o: &Mode) -> bool {
        self.width == o.width && self.height == o.height && self.interlaced == o.interlaced && self.refresh_mhz.abs_diff(o.refresh_mhz) < 600
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let hz = self.refresh_mhz / 1000;
        let frac = self.refresh_mhz % 1000 / 10;
        write!(f, "{}x{}{} @ {}.{:02} Hz", self.width, self.height, if self.interlaced { "i" } else { "" }, hz, frac)?;
        if self.clock_khz > 0 {
            write!(f, "  {}.{:03} MHz", self.clock_khz / 1000, self.clock_khz % 1000)?;
        }
        if self.vic > 0 {
            write!(f, "  VIC {}", self.vic)?;
        }
        Ok(())
    }
}

pub const ESTABLISHED: [(u16, u16, u32); 17] = [
    (800, 600, 60),
    (800, 600, 56),
    (640, 480, 75),
    (640, 480, 72),
    (640, 480, 67),
    (640, 480, 60),
    (720, 400, 88),
    (720, 400, 70),
    (1280, 1024, 75),
    (1024, 768, 75),
    (1024, 768, 70),
    (1024, 768, 60),
    (1024, 768, 87),
    (832, 624, 75),
    (800, 600, 75),
    (800, 600, 72),
    (1152, 870, 75),
];

pub const VICS: [(u8, u16, u16, u32, bool); 34] = [
    (1, 640, 480, 60, false),
    (2, 720, 480, 60, false),
    (3, 720, 480, 60, false),
    (4, 1280, 720, 60, false),
    (5, 1920, 1080, 60, true),
    (16, 1920, 1080, 60, false),
    (17, 720, 576, 50, false),
    (18, 720, 576, 50, false),
    (19, 1280, 720, 50, false),
    (20, 1920, 1080, 50, true),
    (31, 1920, 1080, 50, false),
    (32, 1920, 1080, 24, false),
    (33, 1920, 1080, 25, false),
    (34, 1920, 1080, 30, false),
    (60, 1280, 720, 24, false),
    (61, 1280, 720, 25, false),
    (62, 1280, 720, 30, false),
    (63, 1920, 1080, 120, false),
    (64, 1920, 1080, 100, false),
    (93, 3840, 2160, 24, false),
    (94, 3840, 2160, 25, false),
    (95, 3840, 2160, 30, false),
    (96, 3840, 2160, 50, false),
    (97, 3840, 2160, 60, false),
    (98, 4096, 2160, 24, false),
    (99, 4096, 2160, 25, false),
    (100, 4096, 2160, 30, false),
    (101, 4096, 2160, 50, false),
    (102, 4096, 2160, 60, false),
    (117, 3840, 2160, 100, false),
    (118, 3840, 2160, 120, false),
    (193, 5120, 2160, 120, false),
    (194, 7680, 4320, 24, false),
    (199, 7680, 4320, 60, false),
];

pub fn vic(code: u8) -> Option<Mode> {
    VICS.iter().find(|v| v.0 == code).map(|v| {
        let mut m = Mode::simple(v.1, v.2, v.3, Source::Cea);
        m.interlaced = v.4;
        m.vic = code;
        m
    })
}

pub fn vic_for(mode: &Mode) -> u8 {
    VICS.iter().find(|v| v.1 == mode.width && v.2 == mode.height && v.4 == mode.interlaced && (v.3 * 1000).abs_diff(mode.refresh_mhz) < 600).map_or(0, |v| v.0)
}
