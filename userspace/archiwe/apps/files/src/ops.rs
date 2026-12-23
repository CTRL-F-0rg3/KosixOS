//! File operations: listing, copying and removing whole trees, and the
//! trash (the freedesktop layout: Trash/files plus Trash/info/*.trashinfo).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rt::fs::{self, Error, Result};

pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

impl Entry {
    pub fn hidden(&self) -> bool {
        self.name.starts_with('.')
    }
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') || dir.ends_with(':') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

pub fn parent(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.ends_with(':') {
        return None;
    }
    let (dir, _) = trimmed.rsplit_once('/')?;
    Some(if dir.is_empty() || dir.ends_with(':') { format!("{dir}/") } else { String::from(dir) })
}

pub fn name_of(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(path)
}

/// Folders first, then files, each by name ignoring case.
pub fn list(dir: &str) -> Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = fs::read_dir(dir)?
        .into_iter()
        .map(|e| {
            let path = join(dir, &e.name);
            let size = if e.is_dir { 0 } else { fs::stat(&path).map_or(0, |s| s.size) };
            Entry { name: e.name, path, is_dir: e.is_dir, size }
        })
        .collect();
    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    Ok(entries)
}

fn is_dir(path: &str) -> bool {
    fs::stat(path).is_ok_and(|s| s.is_dir())
}

pub fn remove_all(path: &str) -> Result<()> {
    if is_dir(path) {
        for e in fs::read_dir(path)? {
            remove_all(&join(path, &e.name))?;
        }
    }
    fs::remove(path)
}

pub fn copy_all(from: &str, to: &str) -> Result<()> {
    if to.starts_with(&format!("{}/", from.trim_end_matches('/'))) {
        return Err(Error::Invalid);
    }
    if is_dir(from) {
        fs::mkdir(to)?;
        for e in fs::read_dir(from)? {
            copy_all(&join(from, &e.name), &join(to, &e.name))?;
        }
        return Ok(());
    }
    fs::copy(from, to).map(|_| ())
}

/// Moves within a file system by renaming, across them by copying.
pub fn move_to(from: &str, to: &str) -> Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_all(from, to)?;
    remove_all(from)
}

/// `name`, or `name (2)`, `name (3)`… when it is taken in `dir`.
pub fn free_name(dir: &str, name: &str) -> String {
    if !fs::exists(&join(dir, name)) {
        return String::from(name);
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|candidate| !fs::exists(&join(dir, candidate)))
        .unwrap_or_else(|| String::from(name))
}

pub fn mkdir_all(path: &str) -> Result<()> {
    if is_dir(path) {
        return Ok(());
    }
    if let Some(p) = parent(path) {
        mkdir_all(&p)?;
    }
    fs::mkdir(path)
}

pub struct Trash {
    pub files: String,
    info: String,
}

impl Trash {
    pub fn new(home: &str) -> Trash {
        let base = join(home, ".local/share/Trash");
        Trash { files: join(&base, "files"), info: join(&base, "info") }
    }

    pub fn contains(&self, path: &str) -> bool {
        path.trim_end_matches('/') == self.files || path.starts_with(&format!("{}/", self.files))
    }

    pub fn put(&self, path: &str) -> Result<()> {
        mkdir_all(&self.files)?;
        mkdir_all(&self.info)?;
        let name = free_name(&self.files, name_of(path));
        move_to(path, &join(&self.files, &name))?;
        let info = format!("[Trash Info]\nPath={path}\n");
        fs::write(&join(&self.info, &format!("{name}.trashinfo")), info.as_bytes())
    }

    /// Where a trashed item came from.
    pub fn origin(&self, name: &str) -> Option<String> {
        let info = fs::read_to_string(&join(&self.info, &format!("{name}.trashinfo"))).ok()?;
        info.lines().find_map(|l| l.strip_prefix("Path=")).map(String::from)
    }

    pub fn restore(&self, name: &str) -> Result<String> {
        let origin = self.origin(name).ok_or(Error::NotFound)?;
        let dir = parent(&origin).ok_or(Error::Invalid)?;
        mkdir_all(&dir)?;
        let target = join(&dir, &free_name(&dir, name_of(&origin)));
        move_to(&join(&self.files, name), &target)?;
        let _ = fs::remove(&join(&self.info, &format!("{name}.trashinfo")));
        Ok(target)
    }

    pub fn forget(&self, name: &str) -> Result<()> {
        remove_all(&join(&self.files, name))?;
        let _ = fs::remove(&join(&self.info, &format!("{name}.trashinfo")));
        Ok(())
    }
}

pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let tenths = (value * 10.0) as u64;
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}
