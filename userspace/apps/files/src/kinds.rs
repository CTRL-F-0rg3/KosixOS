//! What a file is and which program opens it.

use alloc::string::String;
use alloc::vec::Vec;

use sys_app::sys_widgets::icons::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Image,
    Audio,
    Video,
    Text,
    Code,
    Web,
    App,
    Archive,
    Other,
}

pub fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}

pub fn kind(name: &str, is_dir: bool) -> Kind {
    if is_dir {
        return Kind::Folder;
    }
    match extension(name).as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "qoi" | "ppm" | "pgm" | "gif" | "svg" | "webp" => Kind::Image,
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" => Kind::Audio,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" => Kind::Video,
        "txt" | "md" | "log" | "conf" | "cfg" | "ini" | "csv" => Kind::Text,
        "rs" | "c" | "h" | "cpp" | "hpp" | "py" | "lua" | "sh" | "toml" | "json" | "java" | "js" | "css" | "zig" | "s" => Kind::Code,
        "html" | "htm" => Kind::Web,
        "app" => Kind::App,
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" => Kind::Archive,
        _ => Kind::Other,
    }
}

pub fn icon(k: Kind) -> Icon {
    match k {
        Kind::Folder => Icon::Folder,
        Kind::Image => Icon::Image,
        Kind::Audio => Icon::Music,
        Kind::Video => Icon::Play,
        Kind::Text => Icon::Text,
        Kind::Code => Icon::Code,
        Kind::Web => Icon::Globe,
        Kind::App => Icon::Apps,
        Kind::Archive | Kind::Other => Icon::File,
    }
}

pub fn type_name(k: Kind, name: &str) -> String {
    let label = match k {
        Kind::Folder => "Folder",
        Kind::Image => "Obraz",
        Kind::Audio => "Dźwięk",
        Kind::Video => "Wideo",
        Kind::Text => "Tekst",
        Kind::Code => "Kod źródłowy",
        Kind::Web => "Strona WWW",
        Kind::App => "Aplikacja",
        Kind::Archive => "Archiwum",
        Kind::Other => "Plik",
    };
    let label = rt::i18n::tr(label);
    let ext = extension(name);
    if k == Kind::Folder || ext.is_empty() { String::from(label) } else { alloc::format!("{label} {}", ext.to_uppercase()) }
}

const IMAGES: &str = "/usr/bin/obrazy";
const MUSIC: &str = "/usr/bin/muzyka";
const VIDEO: &str = "/usr/bin/vlc";
const BROWSER: &str = "/usr/bin/plasma-fox";
const EDITOR: &str = "/usr/bin/aurola-ide";
const ELF: &[u8] = b"\x7fELF";

/// The program and arguments that open `path`; None when nothing can.
pub fn opener(path: &str, k: Kind) -> Option<(String, Vec<String>)> {
    let with = |program: &str| Some((String::from(program), alloc::vec![String::from(path)]));
    let installed = |program: &str| rt::fs::exists(program);
    match k {
        Kind::Image if installed(IMAGES) => with(IMAGES),
        Kind::Audio if installed(MUSIC) => with(MUSIC),
        Kind::Video if installed(VIDEO) => with(VIDEO),
        Kind::Web if installed(BROWSER) => with(BROWSER),
        Kind::App => {
            let text = rt::fs::read_to_string(path).ok()?;
            let exec = text.lines().find_map(|l| l.strip_prefix("exec"))?.trim_start().strip_prefix('=')?.trim();
            Some((String::from(exec), Vec::new()))
        }
        Kind::Text | Kind::Code if installed(EDITOR) => with(EDITOR),
        Kind::Other | Kind::Archive => {
            let head = read_head(path)?;
            if head.starts_with(ELF) {
                Some((String::from(path), Vec::new()))
            } else if looks_like_text(&head) && installed(EDITOR) {
                with(EDITOR)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// No NUL bytes and valid UTF-8, except a character cut at the end.
fn looks_like_text(head: &[u8]) -> bool {
    !head.contains(&0) && core::str::from_utf8(head).map_or_else(|e| e.error_len().is_none(), |_| true)
}

fn read_head(path: &str) -> Option<Vec<u8>> {
    let mut f = rt::fs::File::open(path, rt::fs::O_READ).ok()?;
    let mut buf = alloc::vec![0u8; 4096];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(buf)
}
