use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::fs::{self, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Default)]
pub struct Storage {
    pub model: String,
    pub fs_name: String,
    pub bytes: u64,
    pub total: u64,
    pub free: u64,
    pub label: String,
}

impl Storage {
    pub fn probe() -> Self {
        let start = rt::time::now_ms();
        while !fs::schemes().iter().any(|s| s == "file") && rt::time::now_ms() - start < 3000 {
            rt::time::sleep_ms(20);
        }
        let mut s = Storage::default();
        s.refresh();
        s
    }

    pub fn refresh(&mut self) {
        let Ok(info) = fs::read_to_string("file:?") else {
            return;
        };
        for line in info.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let num = || v.parse().unwrap_or(0);
            match k {
                "system" => self.fs_name = v.into(),
                "etykieta" => self.label = v.into(),
                "dysk" => self.model = v.into(),
                "partycja" => self.bytes = num(),
                "rozmiar" => self.total = num(),
                "wolne" => self.free = num(),
                _ => {}
            }
        }
    }

    pub fn fs_name(&self) -> &str {
        if self.fs_name.is_empty() { "brak" } else { &self.fs_name }
    }

    pub fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let entries = fs::read_dir(path)?;
        Ok(entries
            .into_iter()
            .map(|e| {
                let size = if e.is_dir { 0 } else { fs::stat(&join(path, &e.name)).map(|s| s.size).unwrap_or(0) };
                Entry { name: e.name, is_dir: e.is_dir, size }
            })
            .collect())
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        fs::read(path)
    }

    pub fn write(&self, path: &str, data: &[u8]) -> Result<()> {
        fs::write(path, data)
    }
}

pub fn has_scheme(path: &str) -> bool {
    path.find(':').is_some_and(|i| i > 0 && path[..i].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' || b == b'.'))
}

pub fn canonical(path: &str) -> String {
    if !has_scheme(path) {
        return normalize(path);
    }
    let (scheme, rest) = fs::split_scheme(path);
    if scheme == "file" { normalize(rest) } else { format!("{scheme}:{}", normalize(rest)) }
}

pub fn join(dir: &str, name: &str) -> String {
    if has_scheme(name) {
        return canonical(name);
    }
    let (scheme, base) = if has_scheme(dir) { fs::split_scheme(dir) } else { ("file", dir) };
    let joined = if name.starts_with('/') { String::from(name) } else { format!("{}/{}", base.trim_end_matches('/'), name) };
    if scheme == "file" { normalize(&joined) } else { format!("{scheme}:{}", normalize(&joined)) }
}

pub fn parent(path: &str) -> String {
    join(path, "..")
}

pub fn file_name(path: &str) -> &str {
    let rest = if has_scheme(path) { fs::split_scheme(path).1 } else { path };
    rest.trim_end_matches('/').rsplit('/').next().unwrap_or(rest)
}

pub fn normalize(path: &str) -> String {
    rt::scheme::normalize(path)
}

pub fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{b} B"),
    }
}
