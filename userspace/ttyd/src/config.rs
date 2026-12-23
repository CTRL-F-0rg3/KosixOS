use alloc::string::String;

use rt::dev::{VT_FIRST, VT_GRAPHICS};

const FILE: &str = "/etc/sys/tty.conf";
const FS_WAIT_MS: u64 = 50;
const FS_TRIES: usize = 200;
const MAX_CONSOLES: usize = VT_GRAPHICS - VT_FIRST;

/// Settings from `/etc/sys/tty.conf`; missing keys keep these defaults.
pub struct Config {
    pub consoles: usize,
    pub start: usize,
    pub graphics: bool,
    pub font_size: u16,
    pub login: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { consoles: 1, start: VT_FIRST, graphics: false, font_size: 16, login: String::from("/bin/login") }
    }
}

impl Config {
    /// ttyd is a boot module and may start before the root file system is mounted.
    pub fn load() -> Self {
        for _ in 0..FS_TRIES {
            if let Ok(text) = rt::fs::read_to_string(FILE) {
                return Self::parse(&text);
            }
            if rt::fs::exists("/bin") {
                break;
            }
            rt::time::sleep_ms(FS_WAIT_MS);
        }
        Self::default()
    }

    fn parse(text: &str) -> Self {
        let mut c = Self::default();
        let settings = text.lines().map(str::trim).filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('='));
        for (key, value) in settings.map(|(k, v)| (k.trim(), v.trim())) {
            match key {
                "consoles" => c.consoles = value.parse().unwrap_or(c.consoles),
                "start" => c.start = value.parse().unwrap_or(c.start),
                "graphics" => c.graphics = value == "true",
                "font_size" => c.font_size = value.parse().unwrap_or(c.font_size),
                "login" if !value.is_empty() => c.login = String::from(value),
                _ => {}
            }
        }
        c.consoles = c.consoles.clamp(1, MAX_CONSOLES);
        c.start = c.start.clamp(VT_FIRST, VT_FIRST + c.consoles - 1);
        c.font_size = c.font_size.clamp(8, 64);
        c
    }

    pub fn text_mask(&self) -> u32 {
        ((1 << self.consoles) - 1) << VT_FIRST
    }

    pub fn allowed_mask(&self) -> u32 {
        self.text_mask() | if self.graphics { 1 << VT_GRAPHICS } else { 0 }
    }
}
