use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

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

pub fn reply(id: u64, result: isize, data: &[u8]) {
    call4(SYS_SCHEME_REPLY, id as usize, result as usize, data.as_ptr() as usize, data.len());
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
            let mut pkt = Packet::default();
            let r = recv(0, &mut pkt, &mut self.buf, false);
            if r < 0 {
                crate::time::sleep_ms(10);
                continue;
            }
            let name = self.names.iter().find(|n| n.0 == pkt.scheme).map(|n| n.1.as_str()).unwrap_or("");
            let Some((_, scheme)) = schemes.iter_mut().find(|s| s.0 == name) else {
                reply(pkt.id, Error::NoScheme.code(), &[]);
                continue;
            };
            let len = (pkt.len as usize).min(self.buf.len());
            let (result, out_len) = dispatch(&mut **scheme, &pkt, &mut self.buf[..len], &mut self.out);
            if pkt.pid != 0 || pkt.op != OP_CLOSE {
                reply(pkt.id, result, &self.out[..out_len]);
            }
        }
    }
}

fn code<T>(r: Result<T>, f: impl FnOnce(T) -> isize) -> isize {
    match r {
        Ok(v) => f(v),
        Err(e) => e.code(),
    }
}

fn dispatch(s: &mut dyn Scheme, pkt: &Packet, data: &mut [u8], out: &mut [u8]) -> (isize, usize) {
    let id = pkt.handle as usize;
    match pkt.op {
        OP_OPEN => (code(text(data).and_then(|p| s.open(p, pkt.arg0 as usize, pkt.pid as usize)), |h| h as isize), 0),
        OP_READ => {
            let want = (pkt.len as usize).min(out.len());
            match s.read(id, &mut out[..want]) {
                Ok(n) => (n as isize, n),
                Err(e) => (e.code(), 0),
            }
        }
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
