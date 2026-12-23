use std::hash::{Hash, Hasher};

/// FNV-1a with a final avalanche; stable within one build.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }

    fn finish(&self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u64);

impl Id {
    pub const NULL: Id = Id(0);

    pub fn new(source: impl Hash) -> Id {
        let mut h = IdHasher::default();
        source.hash(&mut h);
        Id(h.finish().max(1))
    }

    pub fn with(self, child: impl Hash) -> Id {
        let mut h = IdHasher::default();
        self.0.hash(&mut h);
        child.hash(&mut h);
        Id(h.finish().max(1))
    }

    pub fn value(self) -> u64 {
        self.0
    }

    pub fn short_debug_format(&self) -> std::string::String {
        format!("{:04X}", self.0 as u16)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Order {
    #[default]
    Background,
    Middle,
    Foreground,
    Tooltip,
    Debug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayerId {
    pub order: Order,
    pub id: Id,
}

impl LayerId {
    pub fn new(order: Order, id: Id) -> LayerId {
        LayerId { order, id }
    }

    pub fn background() -> LayerId {
        LayerId::new(Order::Background, Id::new("background"))
    }

    pub fn debug() -> LayerId {
        LayerId::new(Order::Debug, Id::new("debug"))
    }
}
