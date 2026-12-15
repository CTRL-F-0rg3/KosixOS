#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use sys_app::sys_theme::pairs;
use sys_app::sys_widgets::{Column, Row, Ui};
use sys_app::vise::{Align, Color, Rect, Weight};
use sys_app::{App, Control, Frame};
use sys_shell::apps::Launcher;

rt::entry!(main);

const CONFIG: &str = "/etc/sys/update.conf";
const INSTALLED: &str = "/etc/kosix-version";
const FETCH: &str = "/usr/bin/kosix-fetch";
const FETCH_HTTP_ERROR: i32 = 3;
const COMMITS: usize = 8;

struct Source {
    repo: String,
    branch: String,
}

impl Source {
    fn load() -> Source {
        let text = rt::fs::read_to_string(CONFIG).unwrap_or_default();
        let mut source = Source { repo: String::from("CTRL-F-0rg3/KosixOS"), branch: String::from("main") };
        for (k, v) in pairs(&text) {
            match k {
                "repo" => source.repo = v.into(),
                "branch" => source.branch = v.into(),
                _ => {}
            }
        }
        source
    }

    fn version_url(&self) -> String {
        format!("https://raw.githubusercontent.com/{}/{}/VERSION", self.repo, self.branch)
    }

    fn commits_url(&self) -> String {
        format!("https://api.github.com/repos/{}/commits?sha={}&per_page={COMMITS}", self.repo, self.branch)
    }
}

enum Step {
    Idle,
    Version(usize),
    Commits(usize),
}

struct Change {
    date: String,
    message: String,
}

struct Updates {
    source: Source,
    installed: String,
    latest: Option<String>,
    changes: Vec<Change>,
    step: Step,
    launcher: Launcher,
    error: Option<String>,
}

fn temp(name: &str) -> String {
    format!("/tmp/aktualizacje-{}-{name}", rt::sys::pid())
}

fn json_strings<'a>(json: &'a str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\":\"");
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(at) = rest.find(&needle) {
        rest = &rest[at + needle.len()..];
        let mut value = String::new();
        let mut chars = rest.char_indices();
        let mut end = rest.len();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    end = i + 1;
                    break;
                }
                '\\' => match chars.next() {
                    Some((_, 'n')) => value.push('\n'),
                    Some((_, 't')) => value.push(' '),
                    Some((_, other)) => value.push(other),
                    None => {}
                },
                c => value.push(c),
            }
        }
        out.push(value);
        rest = &rest[end..];
    }
    out
}

fn newer(latest: &str, installed: &str) -> bool {
    let parse = |v: &str| v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parse(latest) > parse(installed)
}

impl Updates {
    fn start(&mut self) {
        let _ = rt::fs::mkdir("/tmp");
        self.error = None;
        self.latest = None;
        self.changes.clear();
        let out = temp("version");
        let url = self.source.version_url();
        self.step = match self.launcher.run(FETCH, &[&url, "-o", &out]) {
            Ok(pid) => Step::Version(pid as usize),
            Err(_) => {
                self.error = Some(format!("Brak programu {FETCH}"));
                Step::Idle
            }
        };
    }

    fn finished(pid: usize) -> Option<i32> {
        match rt::proc::wait(Some(pid), true) {
            Ok(Some(exit)) => Some(exit.code),
            Ok(None) => None,
            Err(_) => Some(-1),
        }
    }

    fn advance(&mut self) -> bool {
        match self.step {
            Step::Idle => false,
            Step::Version(pid) => {
                let Some(code) = Self::finished(pid) else { return false };
                let path = temp("version");
                let text = rt::fs::read_to_string(&path).unwrap_or_default();
                let _ = rt::fs::remove(&path);
                if code != 0 || text.trim().is_empty() {
                    self.error = Some(match code {
                        FETCH_HTTP_ERROR => format!("Repozytorium {} nie udostępnia pliku VERSION na gałęzi {}.", self.source.repo, self.source.branch),
                        _ => String::from("Nie udało się połączyć z serwerem aktualizacji. Sprawdź połączenie z siecią."),
                    });
                    self.step = Step::Idle;
                    return true;
                }
                self.latest = Some(String::from(text.trim()));
                let out = temp("commits");
                let url = self.source.commits_url();
                self.step = self.launcher.run(FETCH, &[&url, "-o", &out]).map_or(Step::Idle, |pid| Step::Commits(pid as usize));
                true
            }
            Step::Commits(pid) => {
                let Some(_) = Self::finished(pid) else { return false };
                let path = temp("commits");
                let json = rt::fs::read_to_string(&path).unwrap_or_default();
                let _ = rt::fs::remove(&path);
                let messages = json_strings(&json, "message");
                let dates = json_strings(&json, "date");
                self.changes = messages
                    .into_iter()
                    .enumerate()
                    .map(|(i, m)| Change { date: dates.get(i * 2).map(|d| String::from(d.get(..10).unwrap_or(d))).unwrap_or_default(), message: String::from(m.lines().next().unwrap_or("")) })
                    .collect();
                self.step = Step::Idle;
                true
            }
        }
    }

    fn busy(&self) -> bool {
        !matches!(self.step, Step::Idle)
    }
}

impl App for Updates {
    fn title(&self) -> String {
        String::from("Aktualizacje")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let p = ui.theme.palette;
        let mut col = Column::new(area.inset(24), 8);
        ui.heading(col.next(34), "Aktualizacje systemu");
        ui.dim(col.next(20), &format!("Źródło: github.com/{} (gałąź {})", self.source.repo, self.source.branch));
        col.skip(8);
        let card = col.next(110);
        ui.panel(card);
        let mut inner = Column::new(card.inset(16), 6);
        ui.text(inner.next(22), &format!("Zainstalowana wersja: KosixOS {}", self.installed), 15, Weight::Medium, p.text, Align::Left);
        let (line, color) = match (&self.error, &self.latest, self.busy()) {
            (Some(e), _, _) => (e.clone(), p.danger),
            (_, _, true) => (String::from("Sprawdzanie…"), p.text_dim),
            (_, Some(v), _) if newer(v, &self.installed) => (format!("Dostępna nowa wersja {v}. Pobierz nowy obraz systemu ze strony projektu."), p.warning),
            (_, Some(v), _) => (format!("System jest aktualny (najnowsza wersja: {v})."), p.success),
            _ => (String::from("Kliknij „Sprawdź”, aby zapytać serwer o nową wersję."), p.text_dim),
        };
        ui.text(inner.next(22), &line, 14, Weight::Regular, color, Align::Left);
        let mut row = Row::new(inner.next(36), 8);
        if ui.primary(row.next(140), if self.busy() { "Sprawdzanie…" } else { "Sprawdź" }) && !self.busy() {
            self.start();
        }
        col.skip(10);
        if !self.changes.is_empty() {
            ui.label(col.next(22), "Ostatnie zmiany w projekcie");
            for change in &self.changes {
                let r = col.next(24);
                if r.bottom() > area.bottom() - 10 {
                    break;
                }
                ui.text(Rect::new(r.x, r.y, 100, r.h), &change.date, 12, Weight::Mono, p.text_dim, Align::Left);
                ui.text(Rect::new(r.x + 104, r.y, r.w - 104, r.h), &change.message, 13, Weight::Regular, p.text, Align::Left);
            }
        }
        if self.busy() {
            let t = (rt::time::now_ms() % 1000) as i32;
            ui.canvas.fill_rect(Rect::new(card.x + card.w * t / 1000, card.bottom() - 3, 60, 3).intersect(&card), Color::hex(0x22B07A));
            return Control::Redraw;
        }
        Control::Continue
    }

    fn tick(&mut self, _now: u64) -> Control {
        if self.advance() { Control::Redraw } else { Control::Continue }
    }

    fn idle_ms(&self) -> u64 {
        if self.busy() { 50 } else { 1000 }
    }
}

fn main() {
    let installed = rt::fs::read_to_string(INSTALLED).map(|v| String::from(v.trim())).unwrap_or_else(|_| String::from("?"));
    let mut app = Updates { source: Source::load(), installed, latest: None, changes: Vec::new(), step: Step::Idle, launcher: Launcher::default(), error: None };
    sys_app::run(&mut app, 720, 560);
}
