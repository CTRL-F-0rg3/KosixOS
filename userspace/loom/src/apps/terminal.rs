use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use luaconf::Lua;
use rt::time::DateTime;
use vise::{Canvas, Color, Rect, Weight, vise};

use super::{Action, App, AppKind, Ctx, Pointer, Power};
use crate::config::parse_color;
use crate::input::{Key, KeyEvent};
use crate::storage::{self, human_size};
use rt::fs::{self, Error};
use crate::theme::{PALETTES, Theme};
use crate::ui::TextField;

const SIZE: u16 = 13;
const LINE_H: i32 = 20;
const PAD: i32 = 14;
const LOGO_W: i32 = 112;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Normal,
    Dim,
    Accent,
    Error,
    Prompt,
}

enum Line {
    Text(String, Style),
    Fetch(Vec<(String, String)>),
}

impl Line {
    fn rows(&self) -> i32 {
        match self {
            Line::Text(..) => 1,
            Line::Fetch(rows) => (rows.len() as i32).max(5) + 1,
        }
    }
}

pub struct Terminal {
    lines: Vec<Line>,
    input: TextField,
    cwd: String,
    history: Vec<String>,
    history_pos: Option<usize>,
    scroll: i32,
    lua: Lua,
    blink: bool,
}

impl Terminal {
    pub fn new(ctx: &Ctx) -> Self {
        let mut t = Terminal {
            lines: Vec::new(),
            input: TextField::default(),
            cwd: String::from("/home"),
            history: Vec::new(),
            history_pos: None,
            scroll: 0,
            lua: Lua::new(),
            blink: true,
        };
        t.say(&format!("KosixOS — terminal loom, konfiguracja: {}", ctx.config_source), Style::Dim);
        t.say("Wpisz 'help', aby zobaczyć dostępne polecenia.", Style::Dim);
        t
    }

    fn say(&mut self, s: &str, style: Style) {
        for l in s.split('\n') {
            self.lines.push(Line::Text(l.into(), style));
        }
        if self.lines.len() > 600 {
            self.lines.drain(..self.lines.len() - 600);
        }
    }

    fn prompt(&self, ctx: &Ctx) -> String {
        let dir = if self.cwd == "/home" {
            String::from("~")
        } else if self.cwd.starts_with("/home/") {
            self.cwd.replacen("/home", "~", 1)
        } else {
            self.cwd.clone()
        };
        format!("{}@{}:{}$ ", ctx.prefs.user, ctx.prefs.hostname, dir)
    }

    fn path(&self, arg: &str) -> String {
        match arg {
            "" | "~" => String::from("/home"),
            a if a.starts_with("~/") => storage::join("/home", &a[2..]),
            a => storage::join(&self.cwd, a),
        }
    }

    fn fail(&mut self, cmd: &str, what: &str, e: Error) {
        self.say(&format!("{cmd}: {what}: {}", e.message()), Style::Error);
    }

    fn remove(&mut self, path: &str, recursive: bool) -> Result<(), Error> {
        if recursive && fs::stat(path)?.is_dir() {
            for e in fs::read_dir(path)? {
                self.remove(&storage::join(path, &e.name), true)?;
            }
        }
        fs::remove(path)
    }

    fn copy(&mut self, from: &str, to: &str, recursive: bool) -> Result<u64, Error> {
        if !fs::stat(from)?.is_dir() {
            return fs::copy(from, to);
        }
        if !recursive {
            return Err(Error::IsDir);
        }
        match fs::mkdir(to) {
            Ok(()) | Err(Error::Exists) => {}
            Err(e) => return Err(e),
        }
        let mut total = 0;
        for e in fs::read_dir(from)? {
            total += self.copy(&storage::join(from, &e.name), &storage::join(to, &e.name), true)?;
        }
        Ok(total)
    }

    fn target(&self, src: &str, dst: &str) -> String {
        let dst = self.path(dst);
        if fs::stat(&dst).is_ok_and(|s| s.is_dir()) { storage::join(&dst, storage::file_name(src)) } else { dst }
    }

    fn power(&mut self, power: Power, rest: &str, ctx: &mut Ctx) {
        if !matches!(rest, "" | "now" | "-h" | "-r" | "teraz") {
            self.say("użycie: poweroff | shutdown [now] | reboot", Style::Error);
            return;
        }
        self.say(if power == Power::Off { "Wyłączanie systemu…" } else { "Ponowne uruchamianie…" }, Style::Accent);
        ctx.act(Action::Power(power));
    }

    fn run(&mut self, line: &str, ctx: &mut Ctx) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let (cmd, rest) = line.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((line, ""));
        let (flags, args): (Vec<&str>, Vec<&str>) = rest.split_whitespace().partition(|a| a.starts_with('-') && a.len() > 1);
        let recursive = flags.iter().any(|f| f.contains('r') || f.contains('R'));
        match cmd {
            "help" => self.say(
                "Pliki:     ls [-l] [ścieżka]   cd   pwd   cat   touch   mkdir   rm [-r]   mv   cp [-r]\n           echo <tekst> [> plik | >> plik]   stat <plik>   open <aplikacja|plik>\n           ścieżki mogą mieć schemat, np. file:/home, boot:/boot, sys:/proc\nSystem:    ps   free   df   disk   schemes   sync   uptime   uname [-a]   date\n           whoami   hostname [nazwa]   neofetch   lock   notify <tekst>\nZasilanie: poweroff   shutdown [now]   reboot\nPulpit:    theme [nazwa]   accent <#hex>   tiling on|off   lua <kod>   clear   exit",
                Style::Normal,
            ),
            "clear" => self.lines.clear(),
            "pwd" => {
                let cwd = self.cwd.clone();
                self.say(&cwd, Style::Normal)
            }
            "echo" => {
                let (text, file, append) = match rest.split_once(">>") {
                    Some((t, f)) => (t.trim(), Some(f.trim()), true),
                    None => match rest.split_once('>') {
                        Some((t, f)) => (t.trim(), Some(f.trim()), false),
                        None => (rest, None, false),
                    },
                };
                let text = text.trim_matches('"');
                match file {
                    Some("") => self.say("echo: brak nazwy pliku", Style::Error),
                    Some(f) => {
                        let target = self.path(f);
                        let mut data = String::from(text);
                        data.push('\n');
                        let r = if append { fs::append(&target, data.as_bytes()) } else { fs::write(&target, data.as_bytes()) };
                        if let Err(e) = r {
                            self.fail("echo", f, e);
                        }
                    }
                    None => self.say(text, Style::Normal),
                }
            }
            "cd" => {
                let target = self.path(rest);
                match fs::stat(&target) {
                    Ok(st) if st.is_dir() => self.cwd = target,
                    Ok(_) => self.fail("cd", rest, Error::NotDir),
                    Err(e) => self.fail("cd", rest, e),
                }
            }
            "ls" | "dir" => {
                let long = flags.iter().any(|f| f.contains('l'));
                let target = self.path(args.first().copied().unwrap_or(&self.cwd.clone()));
                match ctx.storage.list(&target) {
                    Ok(entries) if entries.is_empty() => self.say("(pusty katalog)", Style::Dim),
                    Ok(entries) => {
                        for e in entries {
                            if e.is_dir {
                                self.say(&format!("  {}/", e.name), Style::Accent);
                            } else if long {
                                let st = fs::stat(&storage::join(&target, &e.name)).unwrap_or_default();
                                let d = DateTime::from_unix(st.mtime as i64 + ctx.prefs.timezone as i64 * 60);
                                self.say(
                                    &format!("  {:<28} {:>10}  {:04}-{:02}-{:02} {:02}:{:02}", e.name, human_size(e.size), d.year, d.month, d.day, d.hour, d.minute),
                                    Style::Normal,
                                );
                            } else {
                                self.say(&format!("  {:<28} {}", e.name, human_size(e.size)), Style::Normal);
                            }
                        }
                    }
                    Err(e) => self.fail("ls", &target, e),
                }
            }
            "cat" if args.is_empty() => self.say("użycie: cat <plik>", Style::Error),
            "cat" => {
                for a in args {
                    match ctx.storage.read(&self.path(a)) {
                        Ok(bytes) if bytes.len() > 64 * 1024 || bytes.iter().take(512).any(|&b| b == 0) => {
                            self.say(&format!("cat: {a}: plik binarny ({})", human_size(bytes.len() as u64)), Style::Dim)
                        }
                        Ok(bytes) => self.say(String::from_utf8_lossy(&bytes).replace('\r', "").trim_end(), Style::Normal),
                        Err(e) => self.fail("cat", a, e),
                    }
                }
            }
            "touch" if args.is_empty() => self.say("użycie: touch <plik>", Style::Error),
            "touch" => {
                for a in args {
                    if let Err(e) = fs::File::open(&self.path(a), fs::O_WRITE | fs::O_CREATE) {
                        self.fail("touch", a, e);
                    }
                }
            }
            "mkdir" if args.is_empty() => self.say("użycie: mkdir <katalog>", Style::Error),
            "mkdir" => {
                for a in args {
                    if let Err(e) = fs::mkdir(&self.path(a)) {
                        self.fail("mkdir", a, e);
                    }
                }
            }
            "rm" | "rmdir" if args.is_empty() => self.say("użycie: rm [-r] <ścieżka>", Style::Error),
            "rm" | "rmdir" => {
                for a in args {
                    let target = self.path(a);
                    if target == "/" || target == "/home" {
                        self.say(&format!("{cmd}: {a}: odmowa usunięcia"), Style::Error);
                        continue;
                    }
                    if let Err(e) = self.remove(&target, recursive) {
                        self.fail(cmd, a, e);
                    }
                }
            }
            "mv" | "cp" if args.len() != 2 => self.say(&format!("użycie: {cmd} <źródło> <cel>"), Style::Error),
            "mv" => {
                let from = self.path(args[0]);
                let to = self.target(&from, args[1]);
                let r = match fs::rename(&from, &to) {
                    Err(Error::Invalid) if fs::split_scheme(&from).0 != fs::split_scheme(&to).0 => self.copy(&from, &to, true).and_then(|_| self.remove(&from, true)),
                    r => r,
                };
                if let Err(e) = r {
                    self.fail("mv", args[0], e);
                }
            }
            "cp" => {
                let from = self.path(args[0]);
                let to = self.target(&from, args[1]);
                match self.copy(&from, &to, recursive) {
                    Ok(n) => self.say(&format!("skopiowano {}", human_size(n)), Style::Dim),
                    Err(e) => self.fail("cp", args[0], e),
                }
            }
            "stat" if args.is_empty() => self.say("użycie: stat <ścieżka>", Style::Error),
            "stat" => {
                let target = self.path(args[0]);
                match fs::stat(&target) {
                    Ok(st) => {
                        let d = DateTime::from_unix(st.mtime as i64 + ctx.prefs.timezone as i64 * 60);
                        self.say(
                            &format!(
                                "  ścieżka:     {target}\n  typ:         {}\n  rozmiar:     {} ({} B)\n  uprawnienia: {:o}\n  zmieniono:   {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                                if st.is_dir() { "katalog" } else { "plik" },
                                human_size(st.size),
                                st.size,
                                st.mode,
                                d.year,
                                d.month,
                                d.day,
                                d.hour,
                                d.minute,
                                d.second
                            ),
                            Style::Normal,
                        );
                    }
                    Err(e) => self.fail("stat", args[0], e),
                }
            }
            "open" => {
                if let Some(kind) = AppKind::from_id(rest) {
                    ctx.act(Action::Open(kind));
                } else {
                    let target = self.path(rest);
                    match fs::stat(&target) {
                        Ok(st) if !st.is_dir() => ctx.act(Action::OpenFile(target)),
                        Ok(_) => self.fail("open", rest, Error::IsDir),
                        Err(e) => self.fail("open", rest, e),
                    }
                }
            }
            "schemes" => {
                for name in fs::schemes() {
                    self.say(&format!("  {name}:"), Style::Accent);
                }
            }
            "ps" => match fs::read_to_string("sys:/proc") {
                Ok(t) => self.say(t.trim_end(), Style::Normal),
                Err(e) => self.fail("ps", "sys:/proc", e),
            },
            "df" => match fs::read_to_string("file:?") {
                Ok(t) => {
                    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('='))).unwrap_or("0");
                    let total: u64 = get("rozmiar").parse().unwrap_or(0);
                    let free: u64 = get("wolne").parse().unwrap_or(0);
                    let pct = ((total - free) * 100).checked_div(total).unwrap_or(0);
                    self.say("SCHEMAT  SYSTEM    ROZMIAR   UŻYTE     WOLNE     UŻYCIE", Style::Dim);
                    self.say(&format!("file:    {:<9} {:<9} {:<9} {:<9} {pct}%", get("system"), human_size(total), human_size(total - free), human_size(free)), Style::Normal);
                    if fs::schemes().iter().any(|s| s == "boot") {
                        self.say("boot:    FAT       tylko do odczytu", Style::Normal);
                    }
                }
                Err(e) => self.fail("df", "file:", e),
            },
            "sync" => match fs::File::open("file:/", fs::O_STAT).and_then(|f| f.sync()) {
                Ok(()) => self.say("dane zapisane na dysku", Style::Dim),
                Err(e) => self.fail("sync", "file:", e),
            },
            "whoami" => {
                let u = ctx.prefs.user.clone();
                self.say(&u, Style::Normal)
            }
            "hostname" if rest.is_empty() => {
                let h = ctx.prefs.hostname.clone();
                self.say(&h, Style::Normal)
            }
            "hostname" => {
                let mut prefs = ctx.prefs.clone();
                prefs.hostname = rest.to_string();
                ctx.act(Action::Prefs(alloc::boxed::Box::new(prefs)));
            }
            "poweroff" | "shutdown" | "halt" => self.power(Power::Off, rest, ctx),
            "reboot" | "restart" => self.power(Power::Reboot, rest, ctx),
            "uname" => self.say(if rest == "-a" { "KosixOS 0.1 x86_64 mikrojądro (C/Zig/asm) + userspace Rust" } else { "KosixOS" }, Style::Normal),
            "uptime" => {
                let s = rt::dev::sysinfo().uptime_ns / 1_000_000_000;
                self.say(&format!("działa od {}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), Style::Normal);
            }
            "free" => {
                let i = rt::dev::sysinfo();
                self.say(
                    &format!(
                        "pamięć: {} użyte / {} łącznie ({} wolne)",
                        human_size(i.mem_total - i.mem_free),
                        human_size(i.mem_total),
                        human_size(i.mem_free)
                    ),
                    Style::Normal,
                );
            }
            "date" => {
                let d = DateTime::now(ctx.prefs.timezone);
                self.say(&format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", d.year, d.month, d.day, d.hour, d.minute, d.second), Style::Normal);
            }
            "disk" | "lsblk" => {
                let s = ctx.storage;
                if s.model.is_empty() {
                    self.say("brak dysku z systemem plików KosixFS", Style::Error);
                } else {
                    self.say(&format!("sda  {}", s.model), Style::Normal);
                    self.say("  ├ boot:  FAT (EFI, jądro, moduły)", Style::Dim);
                    self.say(&format!("  └ file:  {} \"{}\"  {}", s.fs_name(), s.label, human_size(s.bytes)), Style::Dim);
                }
            }
            "theme" => {
                if rest.is_empty() {
                    for p in PALETTES.iter() {
                        let mark = if p.id == ctx.theme.palette.id { "*" } else { " " };
                        self.say(&format!(" {mark} {:<8} {}", p.id, p.name), Style::Normal);
                    }
                } else if let Some(i) = Theme::by_id(rest).and_then(|p| PALETTES.iter().position(|q| q.id == p.id)) {
                    ctx.act(Action::SetTheme(i));
                } else {
                    self.say(&format!("theme: nieznany motyw '{rest}'"), Style::Error);
                }
            }
            "accent" => match parse_color(rest) {
                Some(c) => ctx.act(Action::SetAccent(c)),
                None => self.say("accent: podaj kolor w formacie #rrggbb", Style::Error),
            },
            "tiling" => match rest {
                "on" | "wł" => ctx.act(Action::SetTiling(true)),
                "off" | "wył" => ctx.act(Action::SetTiling(false)),
                _ => self.say(if ctx.tiling { "kafelkowanie: włączone" } else { "kafelkowanie: wyłączone" }, Style::Normal),
            },
            "lua" => {
                let r = self.lua.eval(rest);
                for out in core::mem::take(&mut self.lua.output) {
                    self.say(&out, Style::Normal);
                }
                match r {
                    Ok(vals) if !vals.is_empty() => {
                        let s: Vec<String> = vals.iter().map(|v| format!("{v:?}")).collect();
                        self.say(&s.join("\t"), Style::Accent);
                    }
                    Ok(_) => {}
                    Err(e) => self.say(&format!("lua: {e}"), Style::Error),
                }
            }
            "neofetch" | "fetch" => {
                let i = rt::dev::sysinfo();
                let s = i.uptime_ns / 1_000_000_000;
                let rows = alloc::vec![
                    (format!("{}@{}", ctx.prefs.user, ctx.prefs.hostname), String::new()),
                    ("System".into(), "KosixOS 0.1 x86_64".into()),
                    ("Jądro".into(), "mikrojądro kosix (C, Zig, asm)".into()),
                    ("Kompozytor".into(), "loom + vise + vgpu".into()),
                    ("Pliki".into(), format!("{} · schematy: {}", ctx.storage.fs_name(), fs::schemes().join(", "))),
                    ("Motyw".into(), ctx.theme.palette.name.into()),
                    ("Ekran".into(), format!("{}x{}", ctx.stats.width, ctx.stats.height)),
                    ("Pamięć".into(), format!("{} / {}", human_size(i.mem_total - i.mem_free), human_size(i.mem_total))),
                    ("Czas pracy".into(), format!("{} min {} s", s / 60, s % 60)),
                ];
                self.lines.push(Line::Fetch(rows));
            }
            "exit" => ctx.act(Action::CloseSelf),
            "lock" => ctx.act(Action::Lock),
            "notify" if !rest.is_empty() => ctx.act(Action::Notify(rest.to_string())),
            other => self.say(&format!("{other}: nie znaleziono polecenia"), Style::Error),
        }
    }

    fn color(style: Style, ctx: &Ctx) -> Color {
        let p = ctx.theme.palette;
        match style {
            Style::Normal => p.text,
            Style::Dim => p.text_faint,
            Style::Accent => ctx.theme.accent.lighten(if p.dark { 70 } else { 0 }),
            Style::Error => p.close,
            Style::Prompt => p.maximize,
        }
    }

    fn total_rows(&self) -> i32 {
        self.lines.iter().map(|l| l.rows()).sum::<i32>() + 1
    }
}

impl App for Terminal {
    fn kind(&self) -> AppKind {
        AppKind::Terminal
    }

    fn default_size(&self) -> (i32, i32) {
        (640, 400)
    }

    fn tick_interval(&self) -> Option<u64> {
        Some(530)
    }

    fn tick(&mut self, ctx: &mut Ctx) -> bool {
        let on = (ctx.now / 530).is_multiple_of(2);
        let changed = on != self.blink && ctx.focused;
        self.blink = on;
        changed
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx) {
        let t = ctx.theme;
        let bg = t.palette.terminal_bg.with_alpha((t.opacity as u32 * 200 / 100).min(235) as u8);
        vise! { c =>
            rect(area) { radii: 0, 0, t.radius, t.radius; fill: bg; }
        }
        let inner = area.inset(PAD);
        let rows_visible = inner.h / LINE_H;
        let total = self.total_rows();
        let first_row = (total - rows_visible - self.scroll).max(0);
        let prompt = self.prompt(ctx);
        let caret = ctx.focused && self.blink;
        c.clipped(inner, |c| {
            let mut y = inner.y - first_row * LINE_H;
            for line in self.lines.iter() {
                let rows = line.rows();
                if y + rows * LINE_H >= inner.y && y < inner.bottom() {
                    match line {
                        Line::Text(s, style) => {
                            let col = Self::color(*style, ctx);
                            vise! { c => text(s) { at: inner.x, y; size: SIZE; color: col; } }
                        }
                        Line::Fetch(info) => {
                            crate::axolotl::draw(c, inner.x, y + 6, LOGO_W, None);
                            for (i, (k, v)) in info.iter().enumerate() {
                                let ly = y + i as i32 * LINE_H;
                                let kx = inner.x + LOGO_W + 20;
                                if v.is_empty() {
                                    vise! { c => text(k) { at: kx, ly; size: SIZE; weight: bold; color: t.accent.lighten(60); } }
                                } else {
                                    vise! { c =>
                                        text(k) { at: kx, ly; size: SIZE; weight: bold; color: t.accent.lighten(40); }
                                        text(v) { at: kx + 96, ly; size: SIZE; color: t.palette.text; }
                                    }
                                }
                            }
                        }
                    }
                }
                y += rows * LINE_H;
            }
            let pw = c.text(inner.x, y, &prompt, SIZE, Weight::Bold, Self::color(Style::Prompt, ctx));
            self.input.draw(c, inner.x + pw, y, SIZE, t.palette.text, if caret { Some(t.accent.lighten(40)) } else { None });
        });
    }

    fn pointer(&mut self, ev: Pointer, area: Rect, _ctx: &mut Ctx) -> bool {
        if let Pointer::Scroll { dy, .. } = ev {
            let max = (self.total_rows() - (area.h - 2 * PAD) / LINE_H).max(0);
            let s = (self.scroll - dy * 3).clamp(0, max);
            let changed = s != self.scroll;
            self.scroll = s;
            return changed;
        }
        false
    }

    fn key(&mut self, ev: &KeyEvent, ctx: &mut Ctx) -> bool {
        if !ev.pressed {
            return false;
        }
        self.blink = true;
        self.scroll = 0;
        if ev.mods.ctrl && ev.key == Key::Char('l') {
            self.lines.clear();
            return true;
        }
        if ev.mods.ctrl && ev.key == Key::Char('c') {
            let p = self.prompt(ctx);
            self.say(&format!("{p}{}^C", self.input.text), Style::Dim);
            self.input.clear();
            return true;
        }
        match ev.key {
            Key::Enter => {
                let cmd = core::mem::take(&mut self.input.text);
                self.input.cursor = 0;
                let p = self.prompt(ctx);
                self.lines.push(Line::Text(format!("{p}{cmd}"), Style::Dim));
                if !cmd.trim().is_empty() {
                    self.history.push(cmd.clone());
                }
                self.history_pos = None;
                self.run(&cmd, ctx);
                true
            }
            Key::Up if !self.history.is_empty() => {
                let pos = self.history_pos.map(|p| p.saturating_sub(1)).unwrap_or(self.history.len() - 1);
                self.history_pos = Some(pos);
                let h = self.history[pos].clone();
                self.input.set(&h);
                true
            }
            Key::Down if self.history_pos.is_some() => {
                let pos = self.history_pos.unwrap() + 1;
                if pos >= self.history.len() {
                    self.history_pos = None;
                    self.input.clear();
                } else {
                    self.history_pos = Some(pos);
                    let h = self.history[pos].clone();
                    self.input.set(&h);
                }
                true
            }
            _ => self.input.key(ev),
        }
    }
}
