use vise::anim::{ease_out_cubic, progress};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tween {
    from: i32,
    to: i32,
    start: u64,
    duration: u64,
}

impl Tween {
    pub const fn new(value: i32) -> Tween {
        Tween { from: value, to: value, start: 0, duration: 0 }
    }

    pub fn value(&self, now: u64) -> i32 {
        let t = ease_out_cubic(progress(self.start, now, self.duration));
        self.from + (self.to - self.from) * t / 1024
    }

    pub fn target(&self) -> i32 {
        self.to
    }

    pub fn set(&mut self, to: i32, now: u64, duration: u64) {
        if to == self.to {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = now;
        self.duration = duration;
    }

    pub fn jump(&mut self, to: i32) {
        *self = Tween::new(to);
    }

    pub fn running(&self, now: u64) -> bool {
        now < self.start + self.duration && self.from != self.to
    }
}
