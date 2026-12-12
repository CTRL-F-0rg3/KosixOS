#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use accounts::User;
use rt::println;
use rt::time::DateTime;
use sys_shell::Desktop;
use sys_theme::Theme;
use sys_wallpaper::Wallpaper;
use sys_widgets::{Input, TextEdit, Ui, UiState, child, id};
use vise::text::{Align, Weight};
use vise::{Color, Rect};
use wire::Event;

rt::entry!(main);

static REGULAR: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Medium.ttf");
static BOLD: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");

const THEME_PATH: &str = "/etc/sys/theme.conf";
const WALLPAPER_PATH: &str = "/etc/sys/wallpaper.conf";
const LOGGED_IN: usize = 1000;
const UTC_OFFSET_MIN: i32 = 60;
const CARD_W: i32 = 420;
const AVATAR: i32 = 64;
const AVATAR_GAP: i32 = 18;
const WRONG_DELAY_MS: u64 = 700;
const FRAME_MS: u64 = 16;
const KEY_TAB: u16 = 0x2B;
const KEY_LEFT: u16 = 0x50;
const KEY_RIGHT: u16 = 0x4F;
const WEEKDAYS: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const MONTHS: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];

enum Outcome {
    Stay,
    Login(u32),
    Power(&'static str),
}

struct Screen {
    desk: Desktop,
    users: Vec<User>,
    selected: usize,
    password: String,
    error: Option<String>,
    input: Input,
    ui: UiState,
    minute: u32,
    footer: String,
}

fn initial(name: &str) -> String {
    name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

fn avatar_color(uid: u32) -> Color {
    const COLORS: [u32; 6] = [0x8b5cf6, 0x2f9e8f, 0xe0703c, 0x3b82f6, 0xd9467a, 0x7a9e2f];
    Color::hex(COLORS[uid as usize % COLORS.len()])
}

impl Screen {
    fn new(desk: Desktop) -> Screen {
        let users: Vec<User> = accounts::login_users().into_iter().filter(|u| u.uid != 0).collect();
        let host = rt::fs::read_to_string("sys:/hostname").map(|h| String::from(h.trim())).unwrap_or_default();
        let footer = format!("KosixOS · {host}");
        let mut screen = Screen { desk, users, selected: 0, password: String::new(), error: None, input: Input::default(), ui: UiState::default(), minute: u32::MAX, footer };
        let wallpaper = rt::fs::read_to_string(WALLPAPER_PATH).map(|t| Wallpaper::parse(&t)).unwrap_or_default();
        let s = screen.desk.screen;
        let mut img = wallpaper.render_or_default(s.w, s.h);
        sys_wallpaper::darken(&mut img, 70);
        screen.desk.set_wallpaper(&img);
        screen.desk.grab_keyboard(true);
        screen.ui.set_focus(Some(id("password")));
        screen
    }

    fn select(&mut self, index: usize) {
        if index != self.selected {
            self.selected = index;
            self.password.clear();
            self.error = None;
        }
        self.ui.set_focus(Some(id("password")));
    }

    fn submit(&mut self) -> Outcome {
        let Some(user) = self.users.get(self.selected) else { return Outcome::Stay };
        if accounts::verify(&user.name, &self.password) {
            return Outcome::Login(user.uid);
        }
        rt::time::sleep_ms(WRONG_DELAY_MS);
        self.password.clear();
        self.error = Some(String::from(if accounts::is_locked(&user.name) { "Konto jest zablokowane" } else { "Niepoprawne hasło" }));
        Outcome::Stay
    }

    fn keyboard(&mut self) {
        let mut next = None;
        for key in self.input.keys.iter().filter(|k| k.pressed) {
            let n = self.users.len().max(1);
            match key.usage {
                KEY_TAB | KEY_RIGHT if self.password.is_empty() || key.usage == KEY_TAB => next = Some((self.selected + 1) % n),
                KEY_LEFT if self.password.is_empty() => next = Some((self.selected + n - 1) % n),
                _ => {}
            }
        }
        if let Some(i) = next {
            self.select(i);
        }
    }

    fn frame(&mut self) -> Outcome {
        self.keyboard();
        let screen = self.desk.screen;
        let theme = self.desk.theme.clone();
        let now = DateTime::now(UTC_OFFSET_MIN);
        self.minute = now.minute;
        let mut outcome = Outcome::Stay;
        let mut picked = None;
        let mut submit = false;
        {
            let mut canvas = self.desk.overlay();
            canvas.clear(screen);
            let mut ui = Ui::new(&mut canvas, &theme, &self.input, &mut self.ui);
            let p = theme.palette;
            let top = screen.h / 2 - 250;
            ui.text(Rect::new(0, top, screen.w, 96), &format!("{:02}:{:02}", now.hour, now.minute), 84, Weight::Bold, p.text, Align::Center);
            let date = format!("{}, {} {}", WEEKDAYS[now.weekday as usize % 7], now.day, MONTHS[(now.month as usize + 11) % 12]);
            ui.text(Rect::new(0, top + 100, screen.w, 28), &date, 20, Weight::Medium, p.text_dim, Align::Center);

            let card = Rect::new((screen.w - CARD_W) / 2, top + 160, CARD_W, 300);
            ui.glass(card, theme.metrics.radius + 6);
            if self.users.is_empty() {
                ui.text(card.inset(24), "Brak kont użytkowników — dodaj je poleceniem useradd", 15, Weight::Regular, p.text, Align::Center);
            } else {
                let row_w = self.users.len() as i32 * (AVATAR + AVATAR_GAP) - AVATAR_GAP;
                let mut x = card.x + (card.w - row_w) / 2;
                let y = card.y + 26;
                for (i, user) in self.users.iter().enumerate() {
                    let rect = Rect::new(x, y, AVATAR, AVATAR);
                    let r = ui.interact(child(id("avatar"), i), rect.outset(4));
                    if r.hovered {
                        ui.hand();
                    }
                    if r.clicked {
                        picked = Some(i);
                    }
                    let (cx, cy, radius) = (x + AVATAR / 2, y + AVATAR / 2, AVATAR / 2);
                    if i == self.selected {
                        ui.canvas.fill_circle(cx, cy, radius + 4, p.accent);
                    }
                    ui.canvas.fill_circle(cx, cy, radius, avatar_color(user.uid));
                    ui.text(rect, &initial(user.display_name()), 28, Weight::Bold, Color::hex(0xffffff), Align::Center);
                    x += AVATAR + AVATAR_GAP;
                }
                let user = &self.users[self.selected.min(self.users.len() - 1)];
                ui.text(Rect::new(card.x, y + AVATAR + 16, card.w, 30), user.display_name(), 22, Weight::Bold, p.text, Align::Center);
                let detail = if user.is_admin() { format!("{} · administrator", user.name) } else { user.name.clone() };
                ui.text(Rect::new(card.x, y + AVATAR + 46, card.w, 20), &detail, 13, Weight::Regular, p.text_dim, Align::Center);

                let field = Rect::new(card.x + 32, y + AVATAR + 82, card.w - 64 - 110, 40);
                if ui.secret_field(id("password"), field, &mut self.password, "Hasło") == TextEdit::Submitted {
                    submit = true;
                }
                if ui.primary(Rect::new(field.x + field.w + 10, field.y, 100, field.h), "Zaloguj") {
                    submit = true;
                }
                if let Some(e) = &self.error {
                    ui.text(Rect::new(card.x, field.y + field.h + 12, card.w, 20), e, 14, Weight::Medium, p.danger, Align::Center);
                }
            }

            let bottom = Rect::new(screen.w - 330, screen.h - 58, 150, 38);
            if ui.button(bottom, "Uruchom ponownie") {
                outcome = Outcome::Power("reboot");
            }
            if ui.button(Rect::new(bottom.x + 160, bottom.y, 150, 38), "Wyłącz") {
                outcome = Outcome::Power("poweroff");
            }
            ui.text(Rect::new(24, screen.h - 50, 400, 24), &self.footer, 14, Weight::Medium, p.text_dim, Align::Left);
            ui.finish();
        }
        self.desk.damage(screen);
        self.desk.set_cursor(self.ui.cursor());
        self.desk.present();
        self.input.end_frame();
        if let Some(i) = picked {
            self.select(i);
        }
        if submit {
            outcome = self.submit();
        }
        outcome
    }
}

fn power(action: &str) {
    if let Ok(mut f) = rt::fs::File::open("sys:/power", rt::fs::O_WRITE) {
        let _ = f.write_all(action.as_bytes());
    }
}

fn main() {
    vise::text::install(REGULAR, MEDIUM, BOLD);
    let Some(desk) = Desktop::start(Theme::load(THEME_PATH)) else {
        println!("[login-screen] kompozytor odmówił roli powłoki");
        rt::sys::exit(1)
    };
    let mut screen = Screen::new(desk);
    let mut dirty = true;
    loop {
        let wait = if dirty { FRAME_MS } else { 1000 };
        let mut events = 0;
        for event in screen.desk.wait(wait) {
            if screen.input.feed(&event) || matches!(event, Event::Configure { .. }) {
                events += 1;
            }
        }
        let minute = DateTime::now(UTC_OFFSET_MIN).minute;
        if events == 0 && !dirty && minute == screen.minute {
            continue;
        }
        dirty = false;
        match screen.frame() {
            Outcome::Stay => {}
            Outcome::Login(uid) => rt::sys::exit(LOGGED_IN + uid as usize),
            Outcome::Power(action) => power(action),
        }
        if screen.input.active() {
            dirty = true;
        }
    }
}
