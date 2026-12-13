#![no_std]
#![no_main]

//! Installer of the live system: language, disk, account, summary, copying.
//! The work itself is done by fsd (`install:` scheme).

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::fs::{File, O_WRITE};
use rt::i18n::{self, LANGUAGES, Lang, tr, trf};
use sys_app::sys_widgets::{Column, Row, Ui, id};
use sys_app::vise::{Align, Rect, Weight};
use sys_app::{App, Control, Frame};

rt::entry!(main);

const POLL_MS: u64 = 250;
const STEPS: [&str; 5] = ["Język", "Dysk", "Konto", "Podsumowanie", "Instalacja"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd)]
enum Step {
    Language,
    Disk,
    Account,
    Summary,
    Progress,
}

struct Disk {
    index: u32,
    kind: String,
    mib: u64,
    removable: bool,
    model: String,
}

impl Disk {
    fn parse(line: &str) -> Option<Disk> {
        let f: Vec<&str> = line.splitn(5, '\t').collect();
        let [index, kind, mib, removable, model] = f[..] else { return None };
        Some(Disk { index: index.parse().ok()?, kind: kind.into(), mib: mib.parse().ok()?, removable: removable == "1", model: model.into() })
    }

    fn label(&self) -> String {
        let size = if self.mib >= 10 * 1024 { format!("{} GiB", self.mib / 1024) } else { format!("{} MiB", self.mib) };
        let kind = match self.kind.as_str() {
            "nvme" => "NVMe",
            "sata" => "SATA",
            "usb" => "USB",
            "sd" => "SD",
            _ => "?",
        };
        let removable = if self.removable { format!(" · {}", tr("wymienny")) } else { String::new() };
        format!("{} ({kind}, {size}){removable}", self.model)
    }
}

#[derive(Default)]
struct Status {
    state: String,
    done: u64,
    total: u64,
    message: String,
}

impl Status {
    fn read() -> Status {
        let text = rt::fs::read_to_string("install:/status").unwrap_or_default();
        let mut s = Status::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "state" => s.state = v.into(),
                "done" => s.done = v.parse().unwrap_or(0),
                "total" => s.total = v.parse().unwrap_or(1),
                "message" => s.message = v.into(),
                _ => {}
            }
        }
        s
    }

    fn describe(&self) -> String {
        match self.state.as_str() {
            "partitions" => String::from(tr("Tworzenie partycji i kopiowanie programu rozruchowego…")),
            "format" => String::from(tr("Tworzenie systemu plików…")),
            "files" => trf("Kopiowanie plików: {}", &[&self.message]),
            "accounts" => String::from(tr("Zapisywanie kont i ustawień…")),
            "done" => String::from(tr("Instalacja zakończona.")),
            "failed" => {
                let mut parts = self.message.split('\t');
                let template = parts.next().unwrap_or_default();
                let args: Vec<&str> = parts.collect();
                trf("Instalacja nie powiodła się: {}", &[&trf(template, &args)])
            }
            _ => String::from(tr("Przygotowanie…")),
        }
    }
}

struct Installer {
    step: Step,
    lang: usize,
    disks: Vec<Disk>,
    disk: usize,
    full_name: String,
    login: String,
    password: String,
    repeat: String,
    root_password: String,
    hostname: String,
    autologin: bool,
    confirmed: bool,
    error: String,
    status: Status,
    last_poll: u64,
    scroll: i32,
}

fn suggest_login(full_name: &str) -> String {
    let first = full_name.split_whitespace().next().unwrap_or("");
    let ascii = first.chars().filter_map(|c| {
        let c = c.to_lowercase().next()?;
        let plain = match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            c => c,
        };
        plain.is_ascii_alphanumeric().then_some(plain)
    });
    ascii.collect()
}

impl Installer {
    fn new() -> Installer {
        Installer {
            step: Step::Language,
            lang: LANGUAGES.iter().position(|&l| l == i18n::lang()).unwrap_or(0),
            disks: Vec::new(),
            disk: 0,
            full_name: String::new(),
            login: String::new(),
            password: String::new(),
            repeat: String::new(),
            root_password: String::new(),
            hostname: String::from("kosix"),
            autologin: false,
            confirmed: false,
            error: String::new(),
            status: Status::default(),
            last_poll: 0,
            scroll: 0,
        }
    }

    fn load_disks(&mut self) {
        let text = rt::fs::read_to_string("install:/disks").unwrap_or_default();
        self.disks = text.lines().filter_map(Disk::parse).collect();
        // internal disks first: that is where a system usually goes
        self.disks.sort_by_key(|d| (d.removable, d.kind != "nvme", d.index));
        self.disk = 0;
    }

    fn account_error(&self) -> Option<&'static str> {
        if !accounts::valid_name(&self.login) {
            return Some("Niepoprawny login: małe litery, cyfry, '_' i '-', zaczyna się literą.");
        }
        if self.password.is_empty() || self.password != self.repeat {
            return Some("Hasła są puste albo się różnią.");
        }
        let host_ok = !self.hostname.is_empty() && self.hostname.len() <= 63 && self.hostname.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !host_ok {
            return Some("Nazwa komputera: litery, cyfry i '-'.");
        }
        None
    }

    fn start(&mut self) {
        let Some(disk) = self.disks.get(self.disk) else { return };
        let root = if self.root_password.is_empty() { String::new() } else { accounts::hash_password(&self.root_password) };
        let request = format!(
            "device={}\nuser={}\nname={}\npassword={}\nroot={}\nhostname={}\nlang={}\nautologin={}\n",
            disk.index,
            self.login,
            self.full_name.replace(['\n', ':'], " "),
            accounts::hash_password(&self.password),
            root,
            self.hostname,
            LANGUAGES[self.lang].code(),
            self.autologin as u8
        );
        let sent = File::open("install:/start", O_WRITE).and_then(|mut f| f.write_all(request.as_bytes()));
        match sent {
            Ok(()) => {
                self.password.clear();
                self.repeat.clear();
                self.root_password.clear();
                self.status = Status { state: String::from("idle"), total: 1, ..Status::default() };
                self.step = Step::Progress;
            }
            Err(e) => self.error = trf("Nie można rozpocząć instalacji: {}", &[e.message()]),
        }
    }

    fn header(&self, ui: &mut Ui, area: Rect) {
        let p = ui.theme.palette;
        let mut row = Row::new(area, 6);
        for (i, name) in STEPS.iter().enumerate() {
            let r = row.next((area.w - 6 * 4) / 5);
            let current = i == self.step as usize;
            let done = i < self.step as usize;
            let color = if current { p.accent } else if done { p.text } else { p.text_dim };
            ui.canvas.fill_rounded(Rect::new(r.x, r.bottom() - 4, r.w, 4), 2, if current || done { p.accent } else { p.hover });
            ui.text(Rect::new(r.x, r.y, r.w, r.h - 8), tr(name), 13, if current { Weight::Bold } else { Weight::Medium }, color, Align::Center);
        }
    }

    fn language(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(36), tr("Witaj w instalatorze KosixOS"));
        ui.dim(col.next(22), tr("Wybierz język systemu. Możesz go później zmienić w Ustawieniach."));
        col.skip(10);
        let names: Vec<&str> = LANGUAGES.iter().map(|l| l.native_name()).collect();
        let before = self.lang;
        ui.list(id("lang"), col.next(names.len() as i32 * 36 + 8).with_w(320), &names, &mut self.lang, &mut self.scroll);
        if self.lang != before {
            i18n::set_lang(LANGUAGES[self.lang]);
        }
    }

    fn disk_page(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(36), tr("Gdzie zainstalować system?"));
        ui.dim(col.next(22), tr("Cały wybrany dysk zostanie wyczyszczony. Inne systemy i pliki na nim przepadną."));
        col.skip(10);
        if self.disks.is_empty() {
            ui.label(col.next(24), tr("Nie znaleziono dysku NVMe, SATA ani USB, na który można instalować."));
            if ui.button(col.next(36).with_w(180), tr("Szukaj ponownie")) {
                self.load_disks();
            }
            return;
        }
        let labels: Vec<String> = self.disks.iter().map(Disk::label).collect();
        let items: Vec<&str> = labels.iter().map(String::as_str).collect();
        ui.list(id("disks"), col.next((items.len() as i32 * 36 + 8).min(260)).with_w(560), &items, &mut self.disk, &mut self.scroll);
    }

    fn account(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(36), tr("Twoje konto"));
        ui.dim(col.next(22), tr("To konto będzie administratorem (może używać sudo)."));
        col.skip(8);
        let w = 380;
        let before = suggest_login(&self.full_name);
        ui.text_field(id("name"), col.next(34).with_w(w), &mut self.full_name, tr("Imię i nazwisko"));
        if self.login.is_empty() || self.login == before {
            self.login = suggest_login(&self.full_name);
        }
        ui.text_field(id("login"), col.next(34).with_w(w), &mut self.login, tr("Login (małe litery, cyfry, - i _)"));
        ui.secret_field(id("pass"), col.next(34).with_w(w), &mut self.password, tr("Hasło"));
        ui.secret_field(id("repeat"), col.next(34).with_w(w), &mut self.repeat, tr("Powtórz hasło"));
        col.skip(6);
        ui.secret_field(id("root"), col.next(34).with_w(w), &mut self.root_password, tr("Hasło roota (puste = konto root zablokowane)"));
        ui.text_field(id("host"), col.next(34).with_w(w), &mut self.hostname, tr("Nazwa komputera"));
        ui.checkbox(col.next(30).with_w(w), tr("Loguj mnie automatycznie"), &mut self.autologin);
    }

    fn summary(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(36), tr("Podsumowanie"));
        col.skip(6);
        let disk = self.disks.get(self.disk).map(Disk::label).unwrap_or_default();
        let lang: Lang = LANGUAGES[self.lang];
        let lines = [
            trf("Język: {}", &[lang.native_name()]),
            trf("Dysk: {}", &[&disk]),
            trf("Konto: {} ({})", &[&self.full_name, &self.login]),
            trf("Nazwa komputera: {}", &[&self.hostname]),
            String::from(if self.root_password.is_empty() { tr("Konto root: zablokowane") } else { tr("Konto root: własne hasło") }),
            String::from(if self.autologin { tr("Logowanie automatyczne: tak") } else { tr("Logowanie automatyczne: nie") }),
        ];
        for line in &lines {
            ui.label(col.next(24), line);
        }
        col.skip(12);
        ui.checkbox(col.next(30).with_w(560), tr("Rozumiem, że wszystkie dane na tym dysku zostaną usunięte"), &mut self.confirmed);
    }

    fn progress(&mut self, ui: &mut Ui, mut col: Column) {
        ui.heading(col.next(36), tr("Instalacja"));
        col.skip(10);
        let s = &self.status;
        ui.progress(col.next(14).with_w(560), (s.done * 1000 / s.total.max(1)) as i32, 1000);
        col.skip(4);
        ui.dim(col.next(22), &format!("{} MiB / {} MiB", s.done >> 20, s.total >> 20));
        let text = ui_ellipsize(&s.describe());
        ui.label(col.next(24), &text);
        col.skip(12);
        if s.state == "done" {
            ui.dim(col.next(22), tr("Wyjmij nośnik instalacyjny i uruchom komputer ponownie."));
            ui.dim(col.next(22), tr("Jeśli komputer nie widzi systemu, wybierz dysk w menu rozruchu (zwykle F12)."));
            col.skip(8);
            if ui.primary(col.next(36).with_w(220), tr("Uruchom ponownie")) {
                let _ = rt::fs::write("sys:/power", b"reboot");
            }
        } else if s.state == "failed" && ui.button(col.next(36).with_w(220), tr("Wróć")) {
            self.step = Step::Summary;
        }
    }
}

fn ui_ellipsize(s: &str) -> String {
    sys_app::vise::text::ellipsize(s, 14, Weight::Regular, 560)
}

impl App for Installer {
    fn title(&self) -> String {
        String::from(tr("Instalator KosixOS"))
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let shown = (self.step, self.lang);
        let p = ui.theme.palette;
        ui.canvas.fill_rect(area, p.background);
        let inner = area.inset(28);
        self.header(ui, Rect::new(inner.x, inner.y, inner.w, 34));
        let body = Rect::new(inner.x, inner.y + 54, inner.w, inner.h - 54 - 50);
        let col = Column::new(body, 8);
        match self.step {
            Step::Language => self.language(ui, col),
            Step::Disk => self.disk_page(ui, col),
            Step::Account => self.account(ui, col),
            Step::Summary => self.summary(ui, col),
            Step::Progress => self.progress(ui, col),
        }
        if !self.error.is_empty() {
            let r = Rect::new(inner.x, inner.bottom() - 80, inner.w, 22);
            ui.text(r, &self.error.clone(), 13, Weight::Medium, p.accent, Align::Left);
        }
        if self.step != Step::Progress {
            let mut row = Row::new(Rect::new(inner.x, inner.bottom() - 40, inner.w, 40), 10);
            if self.step != Step::Language && ui.button(row.next(140), tr("Wstecz")) {
                self.error.clear();
                self.step = match self.step {
                    Step::Disk => Step::Language,
                    Step::Account => Step::Disk,
                    _ => Step::Account,
                };
            }
            let label = if self.step == Step::Summary { tr("Zainstaluj") } else { tr("Dalej") };
            if ui.primary(row.from_right(160), label) {
                self.error.clear();
                match self.step {
                    Step::Language => {
                        self.load_disks();
                        self.step = Step::Disk;
                    }
                    Step::Disk if !self.disks.is_empty() => self.step = Step::Account,
                    Step::Disk => {}
                    Step::Account => match self.account_error() {
                        Some(e) => self.error = String::from(tr(e)),
                        None => self.step = Step::Summary,
                    },
                    Step::Summary if self.confirmed => self.start(),
                    Step::Summary => self.error = String::from(tr("Zaznacz potwierdzenie, aby kontynuować.")),
                    Step::Progress => {}
                }
            }
        }
        if (self.step, self.lang) != shown { Control::Redraw } else { Control::Continue }
    }

    fn tick(&mut self, now_ms: u64) -> Control {
        if self.step != Step::Progress || now_ms.saturating_sub(self.last_poll) < POLL_MS {
            return Control::Continue;
        }
        self.last_poll = now_ms;
        self.status = Status::read();
        Control::Redraw
    }

    fn idle_ms(&self) -> u64 {
        if self.step == Step::Progress { POLL_MS } else { 1000 }
    }
}

fn main() {
    if !rt::fs::schemes().iter().any(|s| s == "install") {
        rt::err!("{}\n", tr("Instalator działa tylko w systemie uruchomionym z nośnika live."));
        rt::sys::exit(1);
    }
    let mut app = Installer::new();
    sys_app::run(&mut app, 760, 560);
}
