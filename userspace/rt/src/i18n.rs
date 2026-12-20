//! Interface languages.
//!
//! Programs are written with Polish strings; `tr` swaps them for the
//! translation from `/usr/share/locale/<code>.txt`. A catalogue is a list of
//! blocks separated by blank lines: the Polish text, then its translation.
//! `{}` in a text marks an argument filled in by `trf`.
//!
//! The language comes from LANG, else from /etc/sys/locale.conf (`lang = en`).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;

pub const CONFIG: &str = "/etc/sys/locale.conf";
const CATALOGUES: &str = "/usr/share/locale";
const CJK_FONT: &str = "/usr/share/fonts/noto/NotoSansCJK-Regular.ttc";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Pl,
    En,
    Ja,
}

pub const LANGUAGES: [Lang; 3] = [Lang::Pl, Lang::En, Lang::Ja];

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Pl => "pl",
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }

    /// Name of the language in that language, for pickers.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Pl => "Polski",
            Lang::En => "English",
            Lang::Ja => "日本語",
        }
    }

    pub fn locale(self) -> &'static str {
        match self {
            Lang::Pl => "pl_PL.UTF-8",
            Lang::En => "en_US.UTF-8",
            Lang::Ja => "ja_JP.UTF-8",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let code = code.trim();
        LANGUAGES.into_iter().find(|l| code == l.code() || code.starts_with(&alloc::format!("{}_", l.code())))
    }

    pub fn needs_cjk(self) -> bool {
        self == Lang::Ja
    }
}

struct State {
    lang: Lang,
    catalogue: BTreeMap<String, String>,
}

struct Cell(UnsafeCell<Option<State>>);

unsafe impl Sync for Cell {}

static STATE: Cell = Cell(UnsafeCell::new(None));

fn state() -> &'static State {
    let slot = unsafe { &mut *STATE.0.get() };
    slot.get_or_insert_with(|| {
        let lang = env_lang().unwrap_or_else(system_lang);
        State { lang, catalogue: load(lang) }
    })
}

fn env_lang() -> Option<Lang> {
    crate::env::var("LANG").and_then(Lang::from_code)
}

/// The language configured for the whole system (login screen, new users).
pub fn system_lang() -> Lang {
    let text = crate::fs::read_to_string(CONFIG).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "lang")
        .and_then(|(_, v)| Lang::from_code(v))
        .unwrap_or(Lang::Pl)
}

pub fn set_system_lang(lang: Lang) -> crate::fs::Result<()> {
    let text = alloc::format!("# Język interfejsu: pl, en albo ja.\nlang = {}\n", lang.code());
    crate::fs::write(CONFIG, text.as_bytes())
}

/// `LANG=...` for the environment of a new session.
pub fn locale_env(lang: Lang) -> String {
    alloc::format!("LANG={}", lang.locale())
}

fn load(lang: Lang) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if lang == Lang::Pl {
        return map;
    }
    let path = alloc::format!("{CATALOGUES}/{}.txt", lang.code());
    let text = crate::fs::read_to_string(&path).unwrap_or_default();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.starts_with('#')).collect();
        if let [source, translation] = lines[..] {
            map.insert(String::from(source), String::from(translation));
        }
    }
    map
}

pub fn lang() -> Lang {
    state().lang
}

/// Switches this program's language (the installer's first page).
pub fn set_lang(lang: Lang) {
    unsafe { *STATE.0.get() = Some(State { lang, catalogue: load(lang) }) };
}

/// The translation of a Polish interface text, or the text itself.
pub fn tr(text: &str) -> &str {
    match state().catalogue.get(text) {
        Some(t) => t.as_str(),
        None => text,
    }
}

/// Translates `template` and replaces each `{}` with the next argument.
pub fn trf(template: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = tr(template);
    for arg in args {
        let Some((head, tail)) = rest.split_once("{}") else { break };
        out.push_str(head);
        out.push_str(arg);
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// The font for Japanese (and other CJK) text, read on first use.
pub fn cjk_font() -> Option<&'static [u8]> {
    crate::fs::read(CJK_FONT).ok().map(|bytes| &*Vec::leak(bytes))
}

const WEEKDAYS: [[&str; 7]; 3] = [
    ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"],
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    ["月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日", "日曜日"],
];
const WEEKDAYS_SHORT: [[&str; 7]; 3] = [
    ["pon", "wt", "śr", "czw", "pią", "sob", "ndz"],
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    ["月", "火", "水", "木", "金", "土", "日"],
];
/// Polish month names in the genitive, as used in dates ("13 grudnia").
const MONTHS: [[&str; 12]; 3] = [
    ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"],
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
];
const MONTHS_SHORT: [[&str; 12]; 3] = [
    ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"],
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
];

fn index(lang: Lang) -> usize {
    match lang {
        Lang::Pl => 0,
        Lang::En => 1,
        Lang::Ja => 2,
    }
}

/// `weekday` counts from Monday = 0.
pub fn weekday_name(weekday: usize, short: bool) -> &'static str {
    let table = if short { &WEEKDAYS_SHORT } else { &WEEKDAYS };
    table[index(lang())][weekday % 7]
}

/// `month` counts from January = 1.
pub fn month_name(month: u32, short: bool) -> &'static str {
    let table = if short { &MONTHS_SHORT } else { &MONTHS };
    table[index(lang())][(month as usize + 11) % 12]
}

/// "środa, 13 grudnia", "Wednesday, 13 December", "12月13日 水曜日".
/// `weekday` counts from Monday = 0, `month` from January = 1.
pub fn long_date(weekday: usize, day: u32, month: u32) -> String {
    let (w, m) = (weekday_name(weekday, false), month_name(month, false));
    match lang() {
        Lang::Ja => alloc::format!("{m}{day}日 {w}"),
        _ => alloc::format!("{w}, {day} {m}"),
    }
}
