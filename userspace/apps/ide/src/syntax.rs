use alloc::vec::Vec;

use sys_app::sys_theme::Palette;
use sys_app::vise::Color;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Rust,
    C,
    Python,
    Shell,
    Lua,
    Text,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Keyword,
    Type,
    String,
    Number,
    Comment,
}

const RUST: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "dyn",
];
const C: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "return", "short", "signed",
    "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while", "bool", "true", "false", "NULL", "#include", "#define", "#ifdef", "#ifndef", "#endif",
];
const PYTHON: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while", "with", "yield", "self",
];
const LUA: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];
const SHELL: &[&str] = &["if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "in", "function", "return", "export", "local", "echo", "cd", "set"];

impl Language {
    pub fn of(path: &str) -> Language {
        match path.rsplit('.').next().unwrap_or("") {
            "rs" => Language::Rust,
            "c" | "h" | "cpp" | "hpp" | "cc" | "java" | "js" => Language::C,
            "py" => Language::Python,
            "sh" | "ksh" | "conf" => Language::Shell,
            "lua" => Language::Lua,
            _ => Language::Text,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Language::Rust => "Rust",
            Language::C => "C/C++",
            Language::Python => "Python",
            Language::Shell => "Powłoka",
            Language::Lua => "Lua",
            Language::Text => "Tekst",
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Language::Rust => RUST,
            Language::C => C,
            Language::Python => PYTHON,
            Language::Shell => SHELL,
            Language::Lua => LUA,
            Language::Text => &[],
        }
    }

    fn line_comment(self) -> Option<&'static str> {
        match self {
            Language::Rust | Language::C => Some("//"),
            Language::Python | Language::Shell => Some("#"),
            Language::Lua => Some("--"),
            Language::Text => None,
        }
    }
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '#'
}

pub fn tokens(line: &str, lang: Language) -> Vec<(&str, Kind)> {
    let mut out = Vec::new();
    if lang == Language::Text {
        out.push((line, Kind::Plain));
        return out;
    }
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(marker) = lang.line_comment()
            && rest.starts_with(marker)
            && !(lang == Language::C && rest.starts_with("#"))
        {
            out.push((rest, Kind::Comment));
            break;
        }
        let first = rest.chars().next().unwrap_or(' ');
        let (len, kind) = if first == '"' || first == '\'' && lang != Language::Rust {
            let end = rest[1..].char_indices().find(|&(i, c)| c == first && !rest[1..1 + i].ends_with('\\')).map_or(rest.len(), |(i, _)| i + 2);
            (end, Kind::String)
        } else if first.is_ascii_digit() {
            (rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_').unwrap_or(rest.len()), Kind::Number)
        } else if word_char(first) {
            let len = rest.find(|c: char| !word_char(c)).unwrap_or(rest.len());
            let word = &rest[..len];
            let kind = if lang.keywords().contains(&word) {
                Kind::Keyword
            } else if word.chars().next().is_some_and(char::is_uppercase) {
                Kind::Type
            } else {
                Kind::Plain
            };
            (len, kind)
        } else {
            (first.len_utf8(), Kind::Plain)
        };
        let len = len.max(first.len_utf8()).min(rest.len());
        out.push((&rest[..len], kind));
        rest = &rest[len..];
    }
    out
}

pub fn color(kind: Kind, p: &Palette) -> Color {
    match kind {
        Kind::Plain => p.text,
        Kind::Keyword => Color::hex(0xC792EA),
        Kind::Type => Color::hex(0x82AAFF),
        Kind::String => Color::hex(0xC3E88D),
        Kind::Number => Color::hex(0xF78C6C),
        Kind::Comment => p.text_dim,
    }
}
