use crate::sys::*;

pub fn now_ns() -> u64 {
    call0(SYS_TIME_NS) as u64
}

pub fn now_ms() -> u64 {
    now_ns() / 1_000_000
}

pub fn sleep_ns(ns: u64) {
    call1(SYS_SLEEP_NS, ns as usize);
}

pub fn sleep_ms(ms: u64) {
    sleep_ns(ms * 1_000_000);
}

pub fn unix_ns() -> u64 {
    call0(SYS_CLOCK_REALTIME) as u64
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl DateTime {
    pub fn from_unix(secs: i64) -> Self {
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400) as u32;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        DateTime {
            year,
            month,
            day,
            weekday: (days + 3).rem_euclid(7) as u32,
            hour: rem / 3600,
            minute: rem / 60 % 60,
            second: rem % 60,
        }
    }

    pub fn now(utc_offset_minutes: i32) -> Self {
        Self::from_unix((unix_ns() / 1_000_000_000) as i64 + utc_offset_minutes as i64 * 60)
    }
}
