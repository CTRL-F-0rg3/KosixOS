use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use vise::{Canvas, Color, Rect};

use crate::config::Prefs;
use crate::input::KeyEvent;
use crate::storage::Storage;
use crate::theme::Theme;

pub mod about;
pub mod files;
pub mod monitor;
pub mod notes;
pub mod settings;
pub mod terminal;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum AppKind {
    Files,
    Terminal,
    Notes,
    Monitor,
    Settings,
    About,
}

impl AppKind {
    pub const ALL: [AppKind; 6] = [AppKind::Files, AppKind::Terminal, AppKind::Notes, AppKind::Monitor, AppKind::Settings, AppKind::About];

    pub fn id(&self) -> &'static str {
        match self {
            AppKind::Files => "files",
            AppKind::Terminal => "terminal",
            AppKind::Notes => "notes",
            AppKind::Monitor => "monitor",
            AppKind::Settings => "settings",
            AppKind::About => "about",
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            AppKind::Files => "Pliki",
            AppKind::Terminal => "Terminal",
            AppKind::Notes => "Notatnik",
            AppKind::Monitor => "Monitor systemu",
            AppKind::Settings => "Ustawienia",
            AppKind::About => "O systemie",
        }
    }

    pub fn from_id(s: &str) -> Option<AppKind> {
        let s = match s.trim() {
            "appearance" | "wygląd" => "settings",
            s => s,
        };
        AppKind::ALL.iter().copied().find(|k| k.id().eq_ignore_ascii_case(s) || k.name().eq_ignore_ascii_case(s))
    }

    pub fn create(&self, ctx: &Ctx) -> Box<dyn App> {
        match self {
            AppKind::Files => Box::new(files::Files::new(ctx)),
            AppKind::Terminal => Box::new(terminal::Terminal::new(ctx)),
            AppKind::Notes => Box::new(notes::Notes::new(None, ctx)),
            AppKind::Monitor => Box::new(monitor::Monitor::new()),
            AppKind::Settings => Box::new(settings::Settings::new(ctx)),
            AppKind::About => Box::new(about::About::new()),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    Open(AppKind),
    OpenFile(String),
    SetTheme(usize),
    SetAccent(Color),
    SetTiling(bool),
    Prefs(Box<Prefs>),
    Power(Power),
    CloseSelf,
    Lock,
    Notify(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Off,
    Reboot,
}

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub frame_us: u64,
    pub windows: usize,
    pub width: i32,
    pub height: i32,
}

pub struct Ctx<'a> {
    pub theme: &'a Theme,
    pub now: u64,
    pub focused: bool,
    pub storage: &'a Storage,
    pub prefs: &'a Prefs,
    pub stats: Stats,
    pub tiling: bool,
    pub actions: Vec<Action>,
}

impl Ctx<'_> {
    pub fn act(&mut self, a: Action) {
        self.actions.push(a);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Down { x: i32, y: i32, button: u8, double: bool },
    Up { x: i32, y: i32 },
    Move { x: i32, y: i32, held: bool },
    Scroll { x: i32, y: i32, dy: i32 },
    Leave,
}

pub trait App {
    fn kind(&self) -> AppKind;

    fn title(&self) -> String {
        String::from(self.kind().name())
    }

    fn default_size(&self) -> (i32, i32);

    fn min_size(&self) -> (i32, i32) {
        (320, 220)
    }

    fn draw(&mut self, c: &mut Canvas, area: Rect, ctx: &mut Ctx);

    fn pointer(&mut self, _ev: Pointer, _area: Rect, _ctx: &mut Ctx) -> bool {
        false
    }

    fn key(&mut self, _ev: &KeyEvent, _ctx: &mut Ctx) -> bool {
        false
    }

    fn tick(&mut self, _ctx: &mut Ctx) -> bool {
        false
    }

    fn tick_interval(&self) -> Option<u64> {
        None
    }

    fn poll(&mut self, _ctx: &mut Ctx) -> bool {
        false
    }

    fn menus(&self) -> &'static [&'static str] {
        &["Plik", "Edycja", "Widok", "Okno"]
    }
}
