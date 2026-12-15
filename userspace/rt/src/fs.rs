use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::sys::*;

pub const O_READ: usize = 1;
pub const O_WRITE: usize = 2;
pub const O_CREATE: usize = 4;
pub const O_TRUNC: usize = 8;
pub const O_APPEND: usize = 16;
pub const O_DIR: usize = 32;
pub const O_STAT: usize = 64;
pub const O_EXCL: usize = 128;

pub const SEEK_SET: usize = 0;
pub const SEEK_CUR: usize = 1;
pub const SEEK_END: usize = 2;

pub const KIND_FILE: u32 = 1;
pub const KIND_DIR: u32 = 2;
pub const KIND_CHAR: u32 = 3;
pub const KIND_FIFO: u32 = 4;
pub const KIND_SOCKET: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    NoSys,
    NoMemory,
    Denied,
    NoScheme,
    Busy,
    Dead,
    Fault,
    Exists,
    NotFound,
    NotDir,
    IsDir,
    NotEmpty,
    NoSpace,
    Io,
    ReadOnly,
    NameTooLong,
    BadHandle,
    BrokenPipe,
    Other(isize),
}

pub type Result<T> = core::result::Result<T, Error>;

impl Error {
    pub fn code(self) -> isize {
        match self {
            Error::Invalid => -1,
            Error::NoSys => -2,
            Error::NoMemory => -3,
            Error::Denied => -4,
            Error::NoScheme => -5,
            Error::Busy => -6,
            Error::Dead => -7,
            Error::Fault => -8,
            Error::Exists => -10,
            Error::NotFound => -20,
            Error::NotDir => -21,
            Error::IsDir => -22,
            Error::NotEmpty => -23,
            Error::NoSpace => -24,
            Error::Io => -25,
            Error::ReadOnly => -26,
            Error::NameTooLong => -27,
            Error::BadHandle => -28,
            Error::BrokenPipe => -29,
            Error::Other(c) => c,
        }
    }

    pub fn from_code(c: isize) -> Error {
        match c {
            -1 => Error::Invalid,
            -2 => Error::NoSys,
            -3 => Error::NoMemory,
            -4 => Error::Denied,
            -5 => Error::NoScheme,
            -6 => Error::Busy,
            -7 => Error::Dead,
            -8 => Error::Fault,
            -10 => Error::Exists,
            -20 => Error::NotFound,
            -21 => Error::NotDir,
            -22 => Error::IsDir,
            -23 => Error::NotEmpty,
            -24 => Error::NoSpace,
            -25 => Error::Io,
            -26 => Error::ReadOnly,
            -27 => Error::NameTooLong,
            -28 => Error::BadHandle,
            -29 => Error::BrokenPipe,
            c => Error::Other(c),
        }
    }

    pub fn message(self) -> &'static str {
        crate::i18n::tr(self.polish())
    }

    fn polish(self) -> &'static str {
        match self {
            Error::Invalid => "nieprawidłowy argument",
            Error::NoSys => "operacja nieobsługiwana",
            Error::NoMemory => "brak pamięci",
            Error::Denied => "brak uprawnień",
            Error::NoScheme => "nie ma takiego schematu",
            Error::Busy => "zasób zajęty",
            Error::Dead => "usługa schematu nie działa",
            Error::Fault => "błędny adres",
            Error::Exists => "plik już istnieje",
            Error::NotFound => "nie ma takiego pliku ani katalogu",
            Error::NotDir => "to nie jest katalog",
            Error::IsDir => "to jest katalog",
            Error::NotEmpty => "katalog nie jest pusty",
            Error::NoSpace => "brak miejsca na dysku",
            Error::Io => "błąd wejścia/wyjścia",
            Error::ReadOnly => "system plików tylko do odczytu",
            Error::NameTooLong => "za długa nazwa",
            Error::BadHandle => "nieprawidłowy uchwyt",
            Error::BrokenPipe => "zerwany potok",
            Error::Other(_) => "nieznany błąd",
        }
    }
}

fn check(r: isize) -> Result<usize> {
    if r < 0 { Err(Error::from_code(r)) } else { Ok(r as usize) }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stat {
    pub kind: u32,
    pub mode: u32,
    pub size: u64,
    pub mtime: u64,
    pub ctime: u64,
    pub ino: u64,
    pub nlink: u32,
    /// Owner packed as `uid | gid << 16`, so the record keeps the 48-byte
    /// layout that existing binaries expect.
    pub owner: u32,
}

impl Stat {
    pub fn is_dir(&self) -> bool {
        self.kind == KIND_DIR
    }

    pub fn uid(&self) -> u32 {
        self.owner & 0xffff
    }

    pub fn gid(&self) -> u32 {
        self.owner >> 16
    }

    pub fn pack_owner(uid: u32, gid: u32) -> u32 {
        (uid & 0xffff) | (gid & 0xffff) << 16
    }
}

pub const MODE_SETUID: u32 = 0o4000;
pub const MODE_SETGID: u32 = 0o2000;
pub const MODE_STICKY: u32 = 0o1000;

/// `File::call` requests understood by file systems that keep ownership.
pub const CALL_CHMOD: usize = 0x4b01;
pub const CALL_CHOWN: usize = 0x4b02;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

pub struct File {
    fd: usize,
}

impl File {
    pub fn open(path: &str, flags: usize) -> Result<File> {
        check(call3(SYS_OPEN, path.as_ptr() as usize, path.len(), flags)).map(|fd| File { fd })
    }

    pub fn create(path: &str) -> Result<File> {
        File::open(path, O_WRITE | O_CREATE | O_TRUNC)
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        check(call3(SYS_READ, self.fd, buf.as_mut_ptr() as usize, buf.len()))
    }

    pub fn read_to_end(&mut self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut chunk = vec![0u8; 16 * 1024];
        loop {
            let n = self.read(&mut chunk)?;
            if n == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&chunk[..n]);
        }
    }

    pub fn write(&mut self, data: &[u8]) -> Result<usize> {
        check(call3(SYS_WRITE, self.fd, data.as_ptr() as usize, data.len()))
    }

    pub fn write_all(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let n = self.write(data)?;
            if n == 0 {
                return Err(Error::NoSpace);
            }
            data = &data[n..];
        }
        Ok(())
    }

    pub fn seek(&mut self, offset: i64, whence: usize) -> Result<u64> {
        check(call3(SYS_SEEK, self.fd, offset as usize, whence)).map(|v| v as u64)
    }

    pub fn stat(&self) -> Result<Stat> {
        let mut st = Stat::default();
        check(call2(SYS_FSTAT, self.fd, &mut st as *mut Stat as usize)).map(|_| st)
    }

    pub fn sync(&self) -> Result<()> {
        check(call1(SYS_FSYNC, self.fd)).map(|_| ())
    }

    pub fn truncate(&self, size: u64) -> Result<()> {
        check(call2(SYS_FTRUNCATE, self.fd, size as usize)).map(|_| ())
    }

    pub fn call(&self, req: usize, buf: &mut [u8]) -> Result<usize> {
        check(call4(SYS_FCALL, self.fd, req, buf.as_mut_ptr() as usize, buf.len()))
    }

    pub fn fd(&self) -> usize {
        self.fd
    }

    pub fn from_raw(fd: usize) -> File {
        File { fd }
    }

    pub fn into_raw(self) -> usize {
        let fd = self.fd;
        core::mem::forget(self);
        fd
    }

    pub fn dup(&self) -> Result<File> {
        check(call3(SYS_DUP, self.fd, usize::MAX, 0)).map(|fd| File { fd })
    }
}

impl Drop for File {
    fn drop(&mut self) {
        call1(SYS_CLOSE, self.fd);
    }
}

pub fn read(path: &str) -> Result<Vec<u8>> {
    File::open(path, O_READ)?.read_to_end()
}

pub fn read_to_string(path: &str) -> Result<String> {
    read(path).map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub fn write(path: &str, data: &[u8]) -> Result<()> {
    let mut f = File::create(path)?;
    f.write_all(data)?;
    f.sync()
}

pub fn append(path: &str, data: &[u8]) -> Result<()> {
    let mut f = File::open(path, O_WRITE | O_CREATE | O_APPEND)?;
    f.write_all(data)
}

pub fn stat(path: &str) -> Result<Stat> {
    File::open(path, O_STAT)?.stat()
}

pub fn exists(path: &str) -> bool {
    stat(path).is_ok()
}

pub fn read_dir(path: &str) -> Result<Vec<DirEntry>> {
    let raw = File::open(path, O_DIR | O_READ)?.read_to_end()?;
    let text = String::from_utf8_lossy(&raw);
    Ok(text
        .split('\n')
        .filter(|l| !l.is_empty())
        .map(|l| match l.strip_suffix('/') {
            Some(name) => DirEntry { name: name.into(), is_dir: true },
            None => DirEntry { name: l.into(), is_dir: false },
        })
        .collect())
}

pub fn mkdir(path: &str) -> Result<()> {
    check(call2(SYS_MKDIR, path.as_ptr() as usize, path.len())).map(|_| ())
}

pub fn remove(path: &str) -> Result<()> {
    check(call2(SYS_UNLINK, path.as_ptr() as usize, path.len())).map(|_| ())
}

pub fn chmod(path: &str, mode: u32) -> Result<()> {
    let f = File::open(path, O_STAT)?;
    f.call(CALL_CHMOD, &mut mode.to_le_bytes()).map(|_| ())
}

/// `None` keeps the current value, like `chown user:` in a shell.
pub fn chown(path: &str, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
    let f = File::open(path, O_STAT)?;
    let mut req = [0u8; 8];
    req[..4].copy_from_slice(&uid.unwrap_or(u32::MAX).to_le_bytes());
    req[4..].copy_from_slice(&gid.unwrap_or(u32::MAX).to_le_bytes());
    f.call(CALL_CHOWN, &mut req).map(|_| ())
}

/// Resolves a path given on the command line against `PWD`, the working
/// directory the shell passes to its children.
pub fn absolute(path: &str) -> String {
    if path.starts_with('/') || path.contains(':') {
        return String::from(path);
    }
    let cwd = crate::env::var("PWD").filter(|p| p.starts_with('/')).unwrap_or("/");
    crate::scheme::normalize(&alloc::format!("{cwd}/{path}"))
}

pub fn split_scheme(path: &str) -> (&str, &str) {
    match path.find(':') {
        Some(i) if path[..i].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' || b == b'.') => (&path[..i], &path[i + 1..]),
        _ => ("file", path),
    }
}

pub fn rename(from: &str, to: &str) -> Result<()> {
    let (s1, _) = split_scheme(from);
    let (s2, rest) = split_scheme(to);
    if s1 != s2 {
        return Err(Error::Invalid);
    }
    let mut payload = String::from(from);
    payload.push('\0');
    payload.push_str(rest);
    check(call2(SYS_RENAME, payload.as_ptr() as usize, payload.len())).map(|_| ())
}

pub fn copy(from: &str, to: &str) -> Result<u64> {
    let mut src = File::open(from, O_READ)?;
    let mut dst = File::create(to)?;
    let mut buf = vec![0u8; 32 * 1024];
    let mut total = 0u64;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            dst.sync()?;
            return Ok(total);
        }
        dst.write_all(&buf[..n])?;
        total += n as u64;
    }
}

pub fn schemes() -> Vec<String> {
    let mut buf = vec![0u8; 1024];
    let n = call2(SYS_SCHEME_LIST, buf.as_mut_ptr() as usize, buf.len());
    if n <= 0 {
        return Vec::new();
    }
    buf.truncate(n as usize);
    String::from_utf8_lossy(&buf).split('\n').filter(|s| !s.is_empty()).map(String::from).collect()
}
