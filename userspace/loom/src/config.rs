use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use luaconf::{Lua, Value};
use vise::Color;

use crate::apps::AppKind;
use crate::theme::{AMETYST, Theme};

pub const DEFAULT_CONFIG: &str = include_str!("../config/loom.lua");
pub const CONFIG_PATH: &str = "/etc/loom.lua";
pub const SETTINGS_PATH: &str = "/etc/loom-settings.lua";

#[derive(Clone, Debug)]
pub struct Bind {
    pub mods: u8,
    pub key: String,
    pub action: String,
}

pub const MOD_SHIFT: u8 = 1;
pub const MOD_CTRL: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_LOGO: u8 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub theme: Theme,
    pub tiling: bool,
    pub stars: u32,
    pub animations: bool,
    pub shadows: bool,
    pub buttons_right: bool,
    pub clock_seconds: bool,
    pub clock_date: bool,
    pub dock_icon: i32,
    pub polish_layout: bool,
    pub repeat_delay: u64,
    pub repeat_rate: u64,
    pub pointer_speed: i32,
    pub natural_scroll: bool,
    pub double_click: u64,
    pub user: String,
    pub hostname: String,
    pub timezone: i32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: Theme::new(&AMETYST),
            tiling: false,
            stars: 240,
            animations: true,
            shadows: true,
            buttons_right: false,
            clock_seconds: false,
            clock_date: true,
            dock_icon: 44,
            polish_layout: true,
            repeat_delay: 380,
            repeat_rate: 30,
            pointer_speed: 100,
            natural_scroll: false,
            double_click: 400,
            user: String::from("kosix"),
            hostname: String::from("loom"),
            timezone: 60,
        }
    }
}

fn hex(c: Color) -> String {
    alloc::format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Prefs {
    pub fn to_lua(&self) -> String {
        let t = &self.theme;
        alloc::format!(
            "theme = {}\naccent = {}\nopacity = {}\nblur = {}\ngaps = {}\nradius = {}\ntiling = {}\ntimezone = {}\nuser = {}\nhostname = {}\n\n\
             keyboard = {{ layout = {}, repeat_delay = {}, repeat_rate = {} }}\n\
             mouse = {{ speed = {}, natural_scroll = {}, double_click = {} }}\n\
             wallpaper = {{ stars = {} }}\n\
             windows = {{ animations = {}, shadows = {}, buttons = {} }}\n\
             panel = {{ seconds = {}, date = {} }}\n\
             dock_size = {}\n",
            quoted(t.palette.id),
            quoted(&hex(t.accent)),
            t.opacity,
            t.blur,
            t.gaps,
            t.radius,
            self.tiling,
            self.timezone,
            quoted(&self.user),
            quoted(&self.hostname),
            quoted(if self.polish_layout { "pl" } else { "us" }),
            self.repeat_delay,
            self.repeat_rate,
            self.pointer_speed,
            self.natural_scroll,
            self.double_click,
            self.stars,
            self.animations,
            self.shadows,
            quoted(if self.buttons_right { "right" } else { "left" }),
            self.clock_seconds,
            self.clock_date,
            self.dock_icon,
        )
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub prefs: Prefs,
    pub modifier: u8,
    pub dock: Vec<AppKind>,
    pub autostart: Vec<AppKind>,
    pub binds: Vec<Bind>,
    pub source: String,
    pub errors: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            prefs: Prefs::default(),
            modifier: MOD_LOGO,
            dock: vec![AppKind::Files, AppKind::Terminal, AppKind::Notes, AppKind::Monitor, AppKind::Settings],
            autostart: vec![AppKind::Files, AppKind::Settings],
            binds: Vec::new(),
            source: String::from("wbudowana"),
            errors: Vec::new(),
        }
    }
}

pub fn parse_color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(Color::hex(v)),
        8 => Some(Color(v.rotate_right(8))),
        _ => None,
    }
}

fn parse_mods(spec: &str, modifier: u8) -> (u8, String) {
    let mut mods = 0;
    let mut key = String::new();
    for part in spec.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "mod" => mods |= modifier,
            "super" | "logo" | "win" => mods |= MOD_LOGO,
            "shift" => mods |= MOD_SHIFT,
            "ctrl" | "control" => mods |= MOD_CTRL,
            "alt" => mods |= MOD_ALT,
            other => key = other.to_string(),
        }
    }
    (mods, key)
}

fn apps(v: &Value) -> Option<Vec<AppKind>> {
    let t = v.as_table()?;
    Some(t.array().iter().filter_map(|a| a.as_str().and_then(AppKind::from_id)).collect())
}

impl Config {
    pub fn load(sources: &[(&str, String)]) -> Self {
        let mut cfg = Config::default();
        let mut lua = Lua::new();
        if let Err(e) = lua.exec(DEFAULT_CONFIG) {
            cfg.errors.push(alloc::format!("loom.lua (wbudowany): {e}"));
        }
        let mut loaded = Vec::new();
        for (name, text) in sources {
            match lua.exec(text) {
                Ok(_) => loaded.push(*name),
                Err(e) => cfg.errors.push(alloc::format!("{name}: {e}")),
            }
        }
        if !loaded.is_empty() {
            cfg.source = loaded.join(" + ");
        }
        cfg.apply(&lua);
        cfg
    }

    fn apply(&mut self, lua: &Lua) {
        let p = &mut self.prefs;
        if let Some(palette) = lua.global("theme").as_str().and_then(Theme::by_id) {
            p.theme = Theme::new(palette);
        }
        if let Some(c) = lua.global("accent").as_str().and_then(parse_color) {
            p.theme.accent = c;
        }
        let num = |name: &str| lua.global(name).as_num();
        if let Some(v) = num("opacity") {
            p.theme.opacity = v.clamp(30.0, 100.0) as u8;
        }
        if let Some(v) = num("blur") {
            p.theme.blur = v.clamp(0.0, 60.0) as i32;
        }
        if let Some(v) = num("gaps") {
            p.theme.gaps = v.clamp(0.0, 40.0) as i32;
        }
        if let Some(v) = num("radius") {
            p.theme.radius = v.clamp(0.0, 24.0) as i32;
        }
        if let Some(v) = num("timezone") {
            p.timezone = (v as i32).clamp(-720, 840);
        }
        if let Some(v) = num("dock_size") {
            p.dock_icon = v.clamp(32.0, 64.0) as i32;
        }
        if let Some(v) = lua.global("tiling").as_bool() {
            p.tiling = v;
        }
        if let Some(s) = lua.global("user").as_str() {
            p.user = s.into();
        }
        if let Some(s) = lua.global("hostname").as_str() {
            p.hostname = s.into();
        }
        let kb = lua.global("keyboard");
        if let Some(l) = kb.field("layout").as_str() {
            p.polish_layout = l.eq_ignore_ascii_case("pl");
        }
        if let Some(v) = kb.field("repeat_delay").as_num() {
            p.repeat_delay = v.clamp(100.0, 2000.0) as u64;
        }
        if let Some(v) = kb.field("repeat_rate").as_num() {
            p.repeat_rate = v.clamp(1.0, 80.0) as u64;
        }
        let mouse = lua.global("mouse");
        if let Some(v) = mouse.field("speed").as_num() {
            p.pointer_speed = v.clamp(25.0, 300.0) as i32;
        }
        if let Some(v) = mouse.field("natural_scroll").as_bool() {
            p.natural_scroll = v;
        }
        if let Some(v) = mouse.field("double_click").as_num() {
            p.double_click = v.clamp(150.0, 1000.0) as u64;
        }
        if let Some(v) = lua.global("wallpaper").field("stars").as_num() {
            p.stars = v.clamp(0.0, 2000.0) as u32;
        }
        let win = lua.global("windows");
        if let Some(v) = win.field("animations").as_bool() {
            p.animations = v;
        }
        if let Some(v) = win.field("shadows").as_bool() {
            p.shadows = v;
        }
        if let Some(v) = win.field("buttons").as_str() {
            p.buttons_right = v.eq_ignore_ascii_case("right");
        }
        let panel = lua.global("panel");
        if let Some(v) = panel.field("seconds").as_bool() {
            p.clock_seconds = v;
        }
        if let Some(v) = panel.field("date").as_bool() {
            p.clock_date = v;
        }
        if let Some(m) = lua.global("mod").as_str() {
            self.modifier = if m.eq_ignore_ascii_case("alt") { MOD_ALT } else { MOD_LOGO };
        }
        if let Some(d) = apps(&lua.global("dock")) {
            self.dock = d;
        }
        if let Some(a) = apps(&lua.global("autostart")) {
            self.autostart = a;
        }
        if let Some(t) = lua.global("binds").as_table() {
            self.binds = t
                .entries()
                .into_iter()
                .filter_map(|(k, v)| {
                    let (mods, key) = parse_mods(k.as_str()?, self.modifier);
                    Some(Bind { mods, key, action: v.as_str()?.into() })
                })
                .collect();
        }
    }
}
