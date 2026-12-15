use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::cred::Cred;
use crate::fs::{Error, Result, Stat};
use crate::sys::*;

pub const OP_OPEN: u32 = 1;
pub const OP_READ: u32 = 2;
pub const OP_WRITE: u32 = 3;
pub const OP_SEEK: u32 = 4;
pub const OP_CLOSE: u32 = 5;
pub const OP_FSTAT: u32 = 6;
pub const OP_UNLINK: u32 = 7;
pub const OP_MKDIR: u32 = 8;
pub const OP_FSYNC: u32 = 9;
pub const OP_RENAME: u32 = 10;
pub const OP_CALL: u32 = 11;
pub const OP_TRUNCATE: u32 = 12;

const BUFFER: usize = 128 * 1024;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Packet {
    pub id: u64,
    pub op: u32,
    pub pid: u32,
    pub scheme: u64,
    pub handle: u64,
    pub arg0: u64,
    pub arg1: u64,
    pub len: u64,
    pub uid: u32,
    pub gid: u32,
    pub ngroups: u32,
    pub groups: [u32; crate::cred::GROUPS],
}

impl Packet {
    pub fn cred(&self) -> Cred {
        Cred { uid: self.uid, gid: self.gid, ngroups: self.ngroups, groups: self.groups }
    }
}

struct CallerCell(core::cell::UnsafeCell<(usize, Cred)>);

unsafe impl Sync for CallerCell {}

static CALLER: CallerCell = CallerCell(core::cell::UnsafeCell::new((0, Cred { uid: 0, gid: 0, ngroups: 0, groups: [0; crate::cred::GROUPS] })));

/// Pid and credentials of the client whose request `Server` is dispatching.
/// Requests the kernel makes on its own behalf (closing a dropped file) come
/// from pid 0 with root credentials.
pub fn caller() -> (usize, Cred) {
    unsafe { *CALLER.0.get() }
}

fn set_caller(pkt: &Packet) {
    unsafe { *CALLER.0.get() = (pkt.pid as usize, pkt.cred()) }
}

pub trait Scheme {
    fn open(&mut self, path: &str, flags: usize, pid: usize) -> Result<usize>;

    fn read(&mut self, _id: usize, _buf: &mut [u8]) -> Result<usize> {
        Err(Error::BadHandle)
    }

    fn write(&mut self, _id: usize, _data: &[u8]) -> Result<usize> {
        Err(Error::ReadOnly)
    }

    fn seek(&mut self, _id: usize, _offset: i64, _whence: usize) -> Result<u64> {
        Err(Error::Invalid)
    }

    fn close(&mut self, _id: usize) -> Result<()> {
        Ok(())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat>;

    fn fsync(&mut self, _id: usize) -> Result<()> {
        Ok(())
    }

    fn unlink(&mut self, _path: &str) -> Result<()> {
        Err(Error::ReadOnly)
    }

    fn mkdir(&mut self, _path: &str) -> Result<()> {
        Err(Error::ReadOnly)
    }

    fn rename(&mut self, _from: &str, _to: &str) -> Result<()> {
        Err(Error::ReadOnly)
    }

    fn truncate(&mut self, _id: usize, _size: u64) -> Result<()> {
        Err(Error::NoSys)
    }

    fn call(&mut self, _id: usize, _req: usize, _buf: &mut [u8]) -> Result<usize> {
        Err(Error::NoSys)
    }
}

pub fn create(name: &str) -> Result<u64> {
    let r = call2(SYS_SCHEME_CREATE, name.as_ptr() as usize, name.len());
    if r <= 0 { Err(Error::from_code(r)) } else { Ok(r as u64) }
}

pub fn recv(scheme: u64, pkt: &mut Packet, buf: &mut [u8], nonblock: bool) -> isize {
    call5(SYS_SCHEME_RECV, scheme as usize, pkt as *mut Packet as usize, buf.as_mut_ptr() as usize, buf.len(), nonblock as usize)
}

/// Blocking receive that gives up after `timeout_ns` with E_TIMEDOUT.
pub fn recv_timeout(scheme: u64, pkt: &mut Packet, buf: &mut [u8], timeout_ns: u64) -> isize {
    const WITH_TIMEOUT: usize = 2;
    let (pkt, data, len) = (pkt as *mut Packet as usize, buf.as_mut_ptr() as usize, buf.len());
    call6(SYS_SCHEME_RECV, scheme as usize, pkt, data, len, WITH_TIMEOUT, timeout_ns.max(1) as usize)
}

pub fn reply(id: u64, result: isize, data: &[u8]) {
    deliver(id, result, data);
}

/// Answers a request; false when its sender is gone and nothing was delivered.
pub fn deliver(id: u64, result: isize, data: &[u8]) -> bool {
    call4(SYS_SCHEME_REPLY, id as usize, result as usize, data.as_ptr() as usize, data.len()) >= 0
}

pub fn handle_fd(scheme: u64, handle: usize) -> Result<usize> {
    let r = call2(SYS_SCHEME_FD, scheme as usize, handle);
    if r < 0 { Err(Error::from_code(r)) } else { Ok(r as usize) }
}

pub struct Handles<T> {
    slots: Vec<Option<T>>,
}

impl<T> Default for Handles<T> {
    fn default() -> Self {
        Handles { slots: Vec::new() }
    }
}

impl<T> Handles<T> {
    pub fn insert(&mut self, value: T) -> usize {
        match self.slots.iter().position(Option::is_none) {
            Some(i) => {
                self.slots[i] = Some(value);
                i + 1
            }
            None => {
                self.slots.push(Some(value));
                self.slots.len()
            }
        }
    }

    pub fn get(&mut self, id: usize) -> Result<&mut T> {
        id.checked_sub(1).and_then(|i| self.slots.get_mut(i)).and_then(Option::as_mut).ok_or(Error::BadHandle)
    }

    pub fn remove(&mut self, id: usize) -> Result<T> {
        id.checked_sub(1).and_then(|i| self.slots.get_mut(i)).and_then(Option::take).ok_or(Error::BadHandle)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.slots.iter_mut().flatten()
    }
}

pub struct Server {
    names: Vec<(u64, String)>,
    buf: Vec<u8>,
    out: Vec<u8>,
}

impl Default for Server {
    fn default() -> Self {
        Server { names: Vec::new(), buf: vec![0; BUFFER], out: vec![0; BUFFER] }
    }
}

fn text(data: &[u8]) -> Result<&str> {
    core::str::from_utf8(data).map_err(|_| Error::Invalid)
}

impl Server {
    pub fn register(&mut self, name: &str) -> Result<u64> {
        let id = create(name)?;
        self.names.push((id, name.into()));
        Ok(id)
    }

    pub fn serve(&mut self, schemes: &mut [(&str, &mut dyn Scheme)]) -> ! {
        loop {
            if !self.serve_once(schemes, false) {
                crate::time::sleep_ms(10);
            }
        }
    }

    /// Handles at most one request. With `nonblock` it returns `false` right
    /// away when nothing is queued, so a daemon can interleave its own work.
    pub fn serve_once(&mut self, schemes: &mut [(&str, &mut dyn Scheme)], nonblock: bool) -> bool {
        let mut pkt = Packet::default();
        if recv(0, &mut pkt, &mut self.buf, nonblock) < 0 {
            return false;
        }
        self.handle(schemes, &pkt);
        true
    }

    /// Waits at most `timeout_ms` (`u64::MAX`: no limit) for one request;
    /// `false` when none came.
    pub fn serve_within(&mut self, schemes: &mut [(&str, &mut dyn Scheme)], timeout_ms: u64) -> bool {
        if timeout_ms == u64::MAX {
            return self.serve_once(schemes, false);
        }
        let mut pkt = Packet::default();
        if recv_timeout(0, &mut pkt, &mut self.buf, timeout_ms.saturating_mul(1_000_000)) < 0 {
            return false;
        }
        self.handle(schemes, &pkt);
        true
    }

    fn handle(&mut self, schemes: &mut [(&str, &mut dyn Scheme)], pkt: &Packet) {
        let name = self.names.iter().find(|n| n.0 == pkt.scheme).map(|n| n.1.as_str()).unwrap_or("");
        let Some((_, scheme)) = schemes.iter_mut().find(|s| s.0 == name) else {
            reply(pkt.id, Error::NoScheme.code(), &[]);
            return;
        };
        let len = (pkt.len as usize).min(self.buf.len());
        set_caller(pkt);
        let (result, out_len) = dispatch(&mut **scheme, pkt, &mut self.buf[..len], &mut self.out);
        if pkt.pid != 0 || pkt.op != OP_CLOSE {
            reply(pkt.id, result, &self.out[..out_len]);
        }
    }
}

fn code<T>(r: Result<T>, f: impl FnOnce(T) -> isize) -> isize {
    match r {
        Ok(v) => f(v),
        Err(e) => e.code(),
    }
}

/// arg1 of a read or write: arg0 is the offset to use for this request only.
pub const AT_OFFSET: u64 = 1;

fn at_offset<T>(s: &mut dyn Scheme, id: usize, offset: u64, io: impl FnOnce(&mut dyn Scheme) -> Result<T>) -> Result<T> {
    let saved = s.seek(id, 0, crate::fs::SEEK_CUR)?;
    s.seek(id, offset as i64, crate::fs::SEEK_SET)?;
    let result = io(s);
    s.seek(id, saved as i64, crate::fs::SEEK_SET)?;
    result
}

fn dispatch(s: &mut dyn Scheme, pkt: &Packet, data: &mut [u8], out: &mut [u8]) -> (isize, usize) {
    let id = pkt.handle as usize;
    let positional = pkt.arg1 == AT_OFFSET;
    match pkt.op {
        OP_OPEN => (code(text(data).and_then(|p| s.open(p, pkt.arg0 as usize, pkt.pid as usize)), |h| h as isize), 0),
        OP_READ => {
            let want = (pkt.len as usize).min(out.len());
            let buf = &mut out[..want];
            let result = if positional { at_offset(s, id, pkt.arg0, |s| s.read(id, buf)) } else { s.read(id, buf) };
            match result {
                Ok(n) => (n as isize, n),
                Err(e) => (e.code(), 0),
            }
        }
        OP_WRITE if positional => (code(at_offset(s, id, pkt.arg0, |s| s.write(id, data)), |n| n as isize), 0),
        OP_WRITE => (code(s.write(id, data), |n| n as isize), 0),
        OP_TRUNCATE => (code(s.truncate(id, pkt.arg0), |_| 0), 0),
        OP_CALL => {
            let n = data.len();
            match s.call(id, pkt.arg0 as usize, data) {
                Ok(r) => {
                    out[..n].copy_from_slice(data);
                    (r as isize, n)
                }
                Err(e) => (e.code(), 0),
            }
        }
        OP_SEEK => (code(s.seek(id, pkt.arg0 as i64, pkt.arg1 as usize), |p| p as isize), 0),
        OP_CLOSE => (code(s.close(id), |_| 0), 0),
        OP_FSTAT => match s.fstat(id) {
            Ok(st) => {
                let n = core::mem::size_of::<Stat>();
                let bytes = unsafe { core::slice::from_raw_parts(&st as *const Stat as *const u8, n) };
                out[..n].copy_from_slice(bytes);
                (0, n)
            }
            Err(e) => (e.code(), 0),
        },
        OP_FSYNC => (code(s.fsync(id), |_| 0), 0),
        OP_UNLINK => (code(text(data).and_then(|p| s.unlink(p)), |_| 0), 0),
        OP_MKDIR => (code(text(data).and_then(|p| s.mkdir(p)), |_| 0), 0),
        OP_RENAME => {
            let r = text(data).and_then(|t| {
                let (a, b) = t.split_once('\0').ok_or(Error::Invalid)?;
                s.rename(a, b)
            });
            (code(r, |_| 0), 0)
        }
        _ => (Error::NoSys.code(), 0),
    }
}

pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let mut out = String::from("/");
    out.push_str(&parts.join("/"));
    out
}

#[derive(Default)]
pub struct Tree {
    files: alloc::collections::BTreeMap<String, Vec<u8>>,
    handles: Handles<(String, Vec<u8>, usize)>,
}

impl Tree {
    pub fn set(&mut self, name: &str, data: impl Into<Vec<u8>>) {
        self.files.insert(name.into(), data.into());
    }

    fn listing(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for name in self.files.keys() {
            out.extend_from_slice(name.as_bytes());
            out.push(b'\n');
        }
        out
    }
}

impl Scheme for Tree {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        if flags & crate::fs::O_WRITE != 0 {
            return Err(Error::ReadOnly);
        }
        let name = String::from(normalize(path).trim_start_matches('/'));
        let data = if name.is_empty() { self.listing() } else { self.files.get(&name).cloned().ok_or(Error::NotFound)? };
        Ok(self.handles.insert((name, data, 0)))
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let (_, data, pos) = self.handles.get(id)?;
        let start = (*pos).min(data.len());
        let n = buf.len().min(data.len() - start);
        buf[..n].copy_from_slice(&data[start..start + n]);
        *pos += n;
        Ok(n)
    }

    fn seek(&mut self, id: usize, offset: i64, whence: usize) -> Result<u64> {
        let (_, data, pos) = self.handles.get(id)?;
        let base = match whence {
            crate::fs::SEEK_SET => 0,
            crate::fs::SEEK_CUR => *pos as i64,
            crate::fs::SEEK_END => data.len() as i64,
            _ => return Err(Error::Invalid),
        };
        let target = base.checked_add(offset).filter(|t| *t >= 0).ok_or(Error::Invalid)?;
        *pos = target as usize;
        Ok(target as u64)
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let (name, data, _) = self.handles.get(id)?;
        let kind = if name.is_empty() { crate::fs::KIND_DIR } else { crate::fs::KIND_FILE };
        Ok(Stat { kind, mode: 0o444, size: data.len() as u64, nlink: 1, ..Stat::default() })
    }
}
