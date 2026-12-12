use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use rt::time::DateTime;
use vise::Color;

use crate::value::Value;

const WEEKDAYS: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const WEEKDAYS_SHORT: [&str; 7] = ["pon", "wt", "śr", "czw", "pią", "sob", "ndz"];
const MONTHS: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_SHORT: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];

#[derive(Clone, Debug)]
pub enum Command {
    Notify { title: String, body: String, icon: String },
    Launch { target: String, args: Vec<String> },
    Show(String),
    Hide(String),
    Toggle(String),
    Workspace(usize),
    Activate(u64),
    CloseWindow,
    MinimizeWindow,
    MaximizeWindow,
    Wallpaper(String),
    Dark(bool),
    Accent(Color),
    Power(String),
}

#[derive(Clone, Debug, Default)]
pub struct WindowEntry {
    pub id: u64,
    pub title: String,
    pub focused: bool,
    pub minimized: bool,
    pub workspace: usize,
}

#[derive(Default)]
pub struct Host {
    pub commands: Vec<Command>,
    pub now: u64,
    pub utc_offset_min: i32,
    pub workspace: usize,
    pub workspaces: usize,
    pub title: String,
    pub windows: Vec<WindowEntry>,
    pub open: Vec<String>,
    pub screen: (i32, i32),
    pub dark: bool,
    pub apps: Vec<(String, String, String)>,
    pub seed: u64,
}

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or_default()
}

fn text(a: &[Value], i: usize) -> String {
    a.get(i).map(Value::to_str).unwrap_or_default()
}

pub fn strftime(d: &DateTime, fmt: &str) -> String {
    let mut out = String::new();
    let mut chars = fmt.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let wd = d.weekday as usize % 7;
        let mo = (d.month as usize).clamp(1, 12) - 1;
        match chars.next() {
            Some('H') => out += &format!("{:02}", d.hour),
            Some('I') => out += &format!("{:02}", (d.hour + 11) % 12 + 1),
            Some('M') => out += &format!("{:02}", d.minute),
            Some('S') => out += &format!("{:02}", d.second),
            Some('d') => out += &format!("{:02}", d.day),
            Some('e') => out += &d.day.to_string(),
            Some('m') => out += &format!("{:02}", d.month),
            Some('Y') => out += &d.year.to_string(),
            Some('y') => out += &format!("{:02}", d.year % 100),
            Some('A') => out += WEEKDAYS[wd],
            Some('a') => out += WEEKDAYS_SHORT[wd],
            Some('B') => out += MONTHS[mo],
            Some('b') => out += MONTHS_SHORT[mo],
            Some('p') => out += if d.hour < 12 { "AM" } else { "PM" },
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

pub fn parse_hex(s: &str) -> Option<Color> {
    let h = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(Color::hex(v)),
        8 => Some(Color::rgba((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)),
        3 => {
            let (r, g, b) = ((v >> 8 & 15) as u8 * 17, (v >> 4 & 15) as u8 * 17, (v & 15) as u8 * 17);
            Some(Color::rgb(r, g, b))
        }
        _ => None,
    }
}

impl Host {
    pub fn date_time(&self) -> DateTime {
        DateTime::now(self.utc_offset_min)
    }

    fn push(&mut self, c: Command) -> Value {
        self.commands.push(c);
        Value::None
    }

    pub fn is_open(&self, name: &str) -> bool {
        self.open.iter().any(|n| n == name)
    }

    fn random(&mut self) -> u64 {
        if self.seed == 0 {
            self.seed = rt::time::now_ns() | 1;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }
}

pub fn notify(h: &mut Host, a: &[Value]) -> Value {
    let icon = if a.len() > 2 { text(a, 2) } else { String::from("info") };
    h.push(Command::Notify { title: text(a, 0), body: text(a, 1), icon })
}

pub fn launch(h: &mut Host, a: &[Value]) -> Value {
    let args = a.iter().skip(1).map(Value::to_str).collect();
    h.push(Command::Launch { target: text(a, 0), args })
}

pub fn run(h: &mut Host, a: &[Value]) -> Value {
    launch(h, a)
}

pub fn show(h: &mut Host, a: &[Value]) -> Value {
    let name = text(a, 0);
    if !h.is_open(&name) {
        h.open.push(name.clone());
    }
    h.push(Command::Show(name))
}

pub fn hide(h: &mut Host, a: &[Value]) -> Value {
    let name = text(a, 0);
    h.open.retain(|n| *n != name);
    h.push(Command::Hide(name))
}

pub fn toggle(h: &mut Host, a: &[Value]) -> Value {
    let name = text(a, 0);
    if h.is_open(&name) {
        h.open.retain(|n| *n != name);
    } else {
        h.open.push(name.clone());
    }
    h.push(Command::Toggle(name))
}

pub fn is_open(h: &mut Host, a: &[Value]) -> Value {
    Value::Bool(h.is_open(&text(a, 0)))
}

pub fn workspace(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(h.workspace)
}

pub fn workspaces(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(h.workspaces)
}

pub fn switch_workspace(h: &mut Host, a: &[Value]) -> Value {
    let n = arg(a, 0).as_int().clamp(0, h.workspaces.saturating_sub(1) as i64) as usize;
    h.workspace = n;
    h.push(Command::Workspace(n))
}

pub fn windows(h: &mut Host, _a: &[Value]) -> Value {
    let list = h
        .windows
        .iter()
        .map(|w| {
            Value::dict(alloc::vec![
                (Value::from("id"), Value::from(w.id)),
                (Value::from("title"), Value::from(w.title.as_str())),
                (Value::from("focused"), Value::Bool(w.focused)),
                (Value::from("minimized"), Value::Bool(w.minimized)),
                (Value::from("workspace"), Value::from(w.workspace)),
            ])
        })
        .collect();
    Value::list(list)
}

pub fn activate(h: &mut Host, a: &[Value]) -> Value {
    h.push(Command::Activate(arg(a, 0).as_int() as u64))
}

pub fn focused_title(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(h.title.as_str())
}

pub fn close_window(h: &mut Host, _a: &[Value]) -> Value {
    h.push(Command::CloseWindow)
}

pub fn minimize_window(h: &mut Host, _a: &[Value]) -> Value {
    h.push(Command::MinimizeWindow)
}

pub fn maximize_window(h: &mut Host, _a: &[Value]) -> Value {
    h.push(Command::MaximizeWindow)
}

pub fn set_wallpaper(h: &mut Host, a: &[Value]) -> Value {
    h.push(Command::Wallpaper(text(a, 0)))
}

pub fn set_dark(h: &mut Host, a: &[Value]) -> Value {
    let dark = arg(a, 0).truthy();
    h.dark = dark;
    h.push(Command::Dark(dark))
}

pub fn is_dark(h: &mut Host, _a: &[Value]) -> Value {
    Value::Bool(h.dark)
}

pub fn set_accent(h: &mut Host, a: &[Value]) -> Value {
    match parse_hex(&text(a, 0)) {
        Some(c) => h.push(Command::Accent(c)),
        None => Value::None,
    }
}

pub fn time(h: &mut Host, a: &[Value]) -> Value {
    let fmt = if a.is_empty() { String::from("%H:%M") } else { text(a, 0) };
    Value::from(strftime(&h.date_time(), &fmt))
}

pub fn date(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(strftime(&h.date_time(), "%a %e %b"))
}

pub fn now_ms(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(h.now)
}

pub fn random(h: &mut Host, a: &[Value]) -> Value {
    let (lo, hi) = (arg(a, 0).as_int(), arg(a, 1).as_int());
    if hi < lo {
        return Value::Int(lo);
    }
    let span = (hi - lo + 1) as u64;
    Value::Int(lo + (h.random() % span) as i64)
}

pub fn read_file(_h: &mut Host, a: &[Value]) -> Value {
    rt::fs::read_to_string(&text(a, 0)).map_or(Value::None, Value::from)
}

pub fn write_file(_h: &mut Host, a: &[Value]) -> Value {
    Value::Bool(rt::fs::write(&text(a, 0), text(a, 1).as_bytes()).is_ok())
}

pub fn exists(_h: &mut Host, a: &[Value]) -> Value {
    Value::Bool(rt::fs::exists(&text(a, 0)))
}

pub fn power(h: &mut Host, a: &[Value]) -> Value {
    h.push(Command::Power(text(a, 0)))
}

pub fn screen_width(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(h.screen.0)
}

pub fn screen_height(h: &mut Host, _a: &[Value]) -> Value {
    Value::from(h.screen.1)
}

pub fn apps(h: &mut Host, _a: &[Value]) -> Value {
    let list = h
        .apps
        .iter()
        .map(|(id, name, icon)| Value::dict(alloc::vec![(Value::from("id"), Value::from(id.as_str())), (Value::from("name"), Value::from(name.as_str())), (Value::from("icon"), Value::from(icon.as_str()))]))
        .collect();
    Value::list(list)
}

pub fn memory(_h: &mut Host, _a: &[Value]) -> Value {
    let info = rt::dev::sysinfo();
    let mb = |b: u64| Value::from(b / (1024 * 1024));
    Value::list(alloc::vec![mb(info.mem_total.saturating_sub(info.mem_free)), mb(info.mem_total)])
}

pub fn uptime(_h: &mut Host, _a: &[Value]) -> Value {
    let s = rt::dev::sysinfo().uptime_ns / 1_000_000_000;
    Value::from(format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60))
}
