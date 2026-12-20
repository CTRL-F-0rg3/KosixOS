//! Personal settings live in `~/.config/kosix/<name>` and win over the
//! system-wide file in `/etc/sys/<name>`, so changing them needs no
//! administrator password.

use alloc::format;
use alloc::string::String;

pub const SYSTEM_DIR: &str = "/etc/sys";

pub fn user_dir() -> Option<String> {
    crate::env::var("HOME").filter(|h| !h.is_empty() && *h != "/").map(|h| format!("{h}/.config/kosix"))
}

pub fn user_path(name: &str) -> Option<String> {
    user_dir().map(|d| format!("{d}/{name}"))
}

pub fn system_path(name: &str) -> String {
    format!("{SYSTEM_DIR}/{name}")
}

/// The file in effect and its modification time, for change detection.
pub fn active(name: &str) -> Option<(String, u64)> {
    user_path(name).into_iter().chain(core::iter::once(system_path(name))).find_map(|path| crate::fs::stat(&path).ok().map(|st| (path, st.mtime)))
}

pub fn read(name: &str) -> Option<String> {
    active(name).and_then(|(path, _)| crate::fs::read_to_string(&path).ok())
}

pub fn write_user(name: &str, bytes: &[u8]) -> crate::fs::Result<()> {
    let dir = user_dir().ok_or(crate::fs::Error::NotFound)?;
    if let Some((parent, _)) = dir.rsplit_once('/') {
        let _ = crate::fs::mkdir(parent);
    }
    let _ = crate::fs::mkdir(&dir);
    crate::fs::write(&format!("{dir}/{name}"), bytes)
}
