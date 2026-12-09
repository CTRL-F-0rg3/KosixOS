use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::fs::{Error, KIND_FILE, Stat};
use rt::scheme::{self, OP_CLOSE, OP_FSTAT, OP_OPEN, OP_WRITE, Packet};
use vise::global::Global;

struct Ctl {
    scheme: u64,
    handles: BTreeMap<u64, Vec<u8>>,
    next: u64,
    commands: Vec<String>,
    buf: Vec<u8>,
}

static CTL: Global<Ctl> = Global::new();

pub fn init() -> bool {
    match scheme::create("loom") {
        Ok(id) => {
            CTL.set(Ctl { scheme: id, handles: BTreeMap::new(), next: 1, commands: Vec::new(), buf: vec![0; 4096] });
            true
        }
        Err(_) => false,
    }
}

fn push_lines(commands: &mut Vec<String>, pending: &mut Vec<u8>) {
    while let Some(i) = pending.iter().position(|&b| b == b'\n') {
        let line: Vec<u8> = pending.drain(..=i).collect();
        let text: String = String::from_utf8_lossy(&line[..i]).trim().into();
        if !text.is_empty() {
            commands.push(text);
        }
    }
}

pub fn pump() -> Vec<String> {
    let Some(c) = CTL.get() else { return Vec::new() };
    loop {
        let mut pkt = Packet::default();
        if scheme::recv(c.scheme, &mut pkt, &mut c.buf, true) < 0 {
            break;
        }
        let len = (pkt.len as usize).min(c.buf.len());
        match pkt.op {
            OP_OPEN => {
                let path = core::str::from_utf8(&c.buf[..len]).unwrap_or("");
                if path.trim_matches('/') == "ctl" {
                    let id = c.next;
                    c.next += 1;
                    c.handles.insert(id, Vec::new());
                    scheme::reply(pkt.id, id as isize, &[]);
                } else {
                    scheme::reply(pkt.id, Error::NotFound.code(), &[]);
                }
            }
            OP_WRITE => match c.handles.get_mut(&pkt.handle) {
                Some(pending) => {
                    pending.extend_from_slice(&c.buf[..len]);
                    push_lines(&mut c.commands, pending);
                    scheme::reply(pkt.id, len as isize, &[]);
                }
                None => scheme::reply(pkt.id, Error::BadHandle.code(), &[]),
            },
            OP_FSTAT => {
                let st = Stat { kind: KIND_FILE, mode: 0o200, nlink: 1, ..Stat::default() };
                let bytes = unsafe { core::slice::from_raw_parts(&st as *const Stat as *const u8, core::mem::size_of::<Stat>()) };
                scheme::reply(pkt.id, 0, bytes);
            }
            OP_CLOSE => {
                if let Some(mut pending) = c.handles.remove(&pkt.handle) {
                    pending.push(b'\n');
                    push_lines(&mut c.commands, &mut pending);
                }
            }
            _ => scheme::reply(pkt.id, Error::NoSys.code(), &[]),
        }
    }
    core::mem::take(&mut c.commands)
}
