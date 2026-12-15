use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use wire::{Decoration, Opacity};

pub const CONFIG_NAME: &str = "windows.conf";
pub const ANY_WINDOW: &str = "*";

/// One line of windows.conf:
/// `<title or program> = <system|client|none> [<active %> [<inactive %>]]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub pattern: String,
    pub decoration: Decoration,
    pub opacity: Option<Opacity>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowRules {
    pub defaults: Rule,
    pub rules: Vec<Rule>,
}

impl Default for WindowRules {
    fn default() -> Self {
        WindowRules { defaults: Rule { pattern: String::from(ANY_WINDOW), decoration: Decoration::System, opacity: None }, rules: Vec::new() }
    }
}

fn percent_to_alpha(p: u32) -> u8 {
    (p.clamp(10, 100) * 255 / 100) as u8
}

pub fn alpha_to_percent(a: u8) -> u32 {
    (a as u32 * 100 + 127) / 255
}

fn parse_rule(pattern: &str, value: &str) -> Option<Rule> {
    let mut words = value.split_whitespace();
    let decoration = Decoration::parse(words.next()?)?;
    let active = words.next().and_then(|w| w.trim_end_matches('%').parse::<u32>().ok());
    let inactive = words.next().and_then(|w| w.trim_end_matches('%').parse::<u32>().ok());
    let opacity = active.map(|a| Opacity { active: percent_to_alpha(a), inactive: percent_to_alpha(inactive.unwrap_or(a)) });
    Some(Rule { pattern: String::from(pattern.trim()), decoration, opacity })
}

impl Rule {
    pub fn matches(&self, title: &str, program: &str) -> bool {
        let pattern = self.pattern.to_lowercase();
        program.eq_ignore_ascii_case(&self.pattern) || title.to_lowercase().contains(&pattern)
    }

    fn line(&self) -> String {
        match self.opacity {
            Some(o) => format!("{} = {} {} {}\n", self.pattern, self.decoration.name(), alpha_to_percent(o.active), alpha_to_percent(o.inactive)),
            None => format!("{} = {}\n", self.pattern, self.decoration.name()),
        }
    }
}

impl WindowRules {
    pub fn parse(text: &str) -> WindowRules {
        let mut out = WindowRules::default();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let Some((pattern, value)) = line.split_once('=') else { continue };
            let Some(rule) = parse_rule(pattern, value) else { continue };
            if rule.pattern == ANY_WINDOW {
                out.defaults = rule;
            } else {
                out.rules.push(rule);
            }
        }
        out
    }

    pub fn load() -> WindowRules {
        rt::config::read(CONFIG_NAME).map(|t| WindowRules::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self) -> rt::fs::Result<()> {
        rt::config::write_user(CONFIG_NAME, self.text().as_bytes())
    }

    pub fn text(&self) -> String {
        let mut s = String::from("# <tytuł okna albo program> = <system|client|none> [<% aktywnego> [<% nieaktywnego>]]\n");
        s.push_str(&self.defaults.line());
        for r in &self.rules {
            s.push_str(&r.line());
        }
        s
    }

    pub fn default_opacity(&self) -> Opacity {
        self.defaults.opacity.unwrap_or(Opacity::OPAQUE)
    }

    pub fn find(&self, title: &str, program: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.matches(title, program))
    }
}
