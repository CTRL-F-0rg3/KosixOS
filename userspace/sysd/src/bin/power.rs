#![no_std]
#![no_main]

//! power: CPU power state, profiles and live consumption.

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use rt::dev::{self, PowerInfo};
use rt::{err, out};

rt::entry!(main);

const HELP: &str = "\
power                       stan i pomiar z jednej sekundy
power watch                 pomiar co sekundę (Ctrl+C kończy)
power top                   procesy, które najczęściej budzą procesor
power profile <nazwa>       saver | balanced | performance
power idle deep|shallow     głębokie stany C (MWAIT) albo tylko C1
";

const PROFILES: [&str; 3] = ["saver", "balanced", "performance"];

fn info() -> PowerInfo {
    dev::power_info().unwrap_or_else(|| {
        err!("power: jądro nie zwraca informacji o zasilaniu\n");
        rt::sys::exit(1)
    })
}

fn flag(info: &PowerInfo, flag: u32, name: &str) -> String {
    alloc::format!("{name}{} ", if info.has(flag) { "+" } else { "-" })
}

fn idle_state(info: &PowerInfo) -> String {
    if !info.has(dev::POWER_MWAIT) {
        return String::from("HLT (C1)");
    }
    if !info.has(dev::POWER_DEEP_IDLE_ON) {
        return String::from("MWAIT C1");
    }
    let state = (info.idle_hint >> 4) + 1;
    alloc::format!("MWAIT C{state}.{} (hint {:#x})", info.idle_hint & 0xF, info.idle_hint)
}

fn status(info: &PowerInfo) {
    let profile = PROFILES.get(info.profile as usize).copied().unwrap_or("?");
    out!("profil:      {profile}\n");
    out!("bezczynność: {}\n", idle_state(info));
    out!("zegar:       {}\n", if info.has(dev::POWER_TICKLESS) { "tickless (bez stałego taktu w spoczynku)" } else { "stały takt 1000 Hz" });
    if info.max_mhz != 0 {
        out!("taktowanie:  {}-{} MHz (bazowe {} MHz)", info.min_mhz, info.max_mhz, info.base_mhz);
        if info.mhz != 0 {
            out!(", teraz {} MHz", info.mhz);
        }
        out!("\n");
    }
    if info.has(dev::POWER_TEMP) {
        out!("temperatura: {} °C\n", info.temp_c);
    }
    let mut features = String::new();
    for (bit, name) in [
        (dev::POWER_HWP, "hwp"),
        (dev::POWER_EPB, "epb"),
        (dev::POWER_EIST, "eist"),
        (dev::POWER_RAPL, "rapl"),
        (dev::POWER_ARAT, "arat"),
        (dev::POWER_INVARIANT_TSC, "invtsc"),
        (dev::POWER_HYPERVISOR, "vm"),
    ] {
        features.push_str(&flag(info, bit, name));
    }
    out!("funkcje:     {features}\n");
}

fn sample(before: &PowerInfo, after: &PowerInfo) {
    let dt = after.uptime_ns.saturating_sub(before.uptime_ns).max(1);
    let per_second = |d: u64| d * 1_000_000_000 / dt;
    let wakeups = per_second(after.timer_irqs - before.timer_irqs);
    let idle = (after.idle_ns - before.idle_ns) * 100 / (dt * after.cpus.max(1) as u64);
    out!("przerwania zegara: {wakeups}/s   bezczynność CPU: {}%", idle.min(100));
    if after.has(dev::POWER_RAPL) {
        let mw = per_second(after.energy_uj - before.energy_uj) / 1000;
        out!("   pakiet CPU: {}.{:02} W", mw / 1000, mw % 1000 / 10);
    }
    if after.mhz != 0 {
        out!("   {} MHz", after.mhz);
    }
    if after.has(dev::POWER_TEMP) {
        out!("   {} °C", after.temp_c);
    }
    out!("\n");
}

fn measure() -> PowerInfo {
    let before = info();
    rt::time::sleep_ms(1000);
    let after = info();
    sample(&before, &after);
    after
}

fn wakers() -> Vec<dev::PowerWaker> {
    let mut buf = [dev::PowerWaker::default(); 256];
    let n = dev::power_wakers(&mut buf);
    buf[..n].to_vec()
}

/// Wakeups per second over two seconds, busiest first.
fn top() {
    let before = wakers();
    let start = info();
    rt::time::sleep_ms(2000);
    let after = wakers();
    let end = info();
    sample(&start, &end);
    let mut rows: Vec<(u64, dev::PowerWaker)> = after
        .iter()
        .map(|w| {
            let old = before.iter().find(|b| b.pid == w.pid).map_or(0, |b| b.wakeups);
            ((w.wakeups - old) / 2, *w)
        })
        .filter(|(rate, _)| *rate > 0)
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    out!("\n wybudzeń/s    pid  proces\n");
    for (rate, w) in rows.iter().take(20) {
        out!("{rate:>11} {:>6}  {}\n", w.pid, w.name());
    }
    if rows.is_empty() {
        out!("  żaden proces nie budził się z powodu timeoutu\n");
    }
}

fn check(result: isize, what: &str) {
    match result {
        0 => out!("{what}\n"),
        -4 => {
            err!("power: brak uprawnień (użyj sudo)\n");
            rt::sys::exit(1)
        }
        _ => {
            err!("power: ten procesor tego nie obsługuje\n");
            rt::sys::exit(1)
        }
    }
}

fn main() -> i32 {
    let args = rt::env::args();
    match args.get(1).map(String::as_str) {
        None | Some("status") => {
            status(&info());
            measure();
        }
        Some("watch") => loop {
            measure();
        },
        Some("top") => top(),
        Some("profile") => {
            let Some(index) = args.get(2).and_then(|n| PROFILES.iter().position(|p| p == n)) else {
                err!("power: profil to saver, balanced albo performance\n");
                return 1;
            };
            check(dev::set_power_profile(index as u32), "profil ustawiony");
        }
        Some("idle") => {
            let on = match args.get(2).map(String::as_str) {
                Some("deep") => true,
                Some("shallow") => false,
                _ => {
                    err!("power: idle deep albo idle shallow\n");
                    return 1;
                }
            };
            check(dev::set_deep_idle(on), if on { "głębokie stany C włączone" } else { "tylko C1" });
        }
        _ => out!("{HELP}"),
    }
    0
}
