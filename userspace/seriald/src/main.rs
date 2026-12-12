#![no_std]
#![no_main]

extern crate alloc;

mod uart;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::fs::{Error, KIND_CHAR, KIND_DIR, KIND_FILE, Stat};
use rt::hw;
use rt::println;
use rt::scheme::{self, OP_CALL, OP_CLOSE, OP_FSTAT, OP_FSYNC, OP_OPEN, OP_READ, OP_SEEK, OP_WRITE, Packet};

use uart::Uart;

rt::entry!(main);

const PORTS: [(&str, u16, u8); 3] = [("ttyS1", 0x2F8, 3), ("ttyS2", 0x3E8, 4), ("ttyS3", 0x2E8, 3)];
const CALL_GET_BAUD: u64 = 1;
const CALL_SET_BAUD: u64 = 2;
const IDLE_NS: u64 = 10_000_000;
const BUFFER: usize = 64 * 1024;

enum Node {
    Text { data: Vec<u8>, pos: usize, dir: bool },
    Port(usize),
}

struct Waiter {
    id: u64,
    len: usize,
}

struct Daemon {
    uarts: Vec<Uart>,
    handles: BTreeMap<usize, Node>,
    next: usize,
    reads: Vec<Vec<Waiter>>,
    buf: Vec<u8>,
}

fn stat_bytes(st: &Stat) -> &[u8] {
    unsafe { core::slice::from_raw_parts(st as *const Stat as *const u8, core::mem::size_of::<Stat>()) }
}

impl Daemon {
    fn listing(&self) -> Vec<u8> {
        let mut s = String::new();
        for u in self.uarts.iter() {
            s.push_str(u.name);
            s.push('\n');
        }
        s.push_str("status\n");
        s.into_bytes()
    }

    fn status(&self) -> Vec<u8> {
        let mut s = String::new();
        for u in self.uarts.iter() {
            s.push_str(&u.status());
        }
        s.into_bytes()
    }

    fn open(&mut self, path: &str) -> Result<usize, Error> {
        let path = path.trim_matches('/');
        let node = match path {
            "" => Node::Text { data: self.listing(), pos: 0, dir: true },
            "status" => Node::Text { data: self.status(), pos: 0, dir: false },
            name => Node::Port(self.uarts.iter().position(|u| u.name == name).ok_or(Error::NotFound)?),
        };
        self.next += 1;
        self.handles.insert(self.next, node);
        Ok(self.next)
    }

    fn handle(&mut self, pkt: &Packet) {
        let len = (pkt.len as usize).min(self.buf.len());
        if pkt.op == OP_OPEN {
            let path = core::str::from_utf8(&self.buf[..len]).map(String::from).map_err(|_| Error::Invalid);
            let r = path.and_then(|p| self.open(&p));
            scheme::reply(pkt.id, r.map_or_else(|e| e.code(), |h| h as isize), &[]);
            return;
        }
        let id = pkt.handle as usize;
        let Some(node) = self.handles.get_mut(&id) else {
            if pkt.op != OP_CLOSE {
                scheme::reply(pkt.id, Error::BadHandle.code(), &[]);
            }
            return;
        };
        match (pkt.op, node) {
            (OP_CLOSE, _) => {
                self.handles.remove(&id);
            }
            (OP_READ, Node::Text { data, pos, .. }) => {
                let n = (pkt.len as usize).min(data.len() - *pos);
                scheme::reply(pkt.id, n as isize, &data[*pos..*pos + n]);
                *pos += n;
            }
            (OP_SEEK, Node::Text { data, pos, .. }) => {
                *pos = (pkt.arg0 as usize).min(data.len());
                scheme::reply(pkt.id, *pos as isize, &[]);
            }
            (OP_FSTAT, Node::Text { data, dir, .. }) => {
                let kind = if *dir { KIND_DIR } else { KIND_FILE };
                let st = Stat { kind, mode: 0o444, size: data.len() as u64, nlink: 1, ..Stat::default() };
                scheme::reply(pkt.id, 0, stat_bytes(&st));
            }
            (OP_READ, Node::Port(p)) => {
                let p = *p;
                if self.uarts[p].rx.is_empty() {
                    self.reads[p].push(Waiter { id: pkt.id, len: pkt.len as usize });
                } else {
                    let out = take(&mut self.uarts[p], pkt.len as usize);
                    scheme::reply(pkt.id, out.len() as isize, &out);
                }
            }
            (OP_WRITE, Node::Port(p)) => {
                let n = self.uarts[*p].write(&self.buf[..len]);
                scheme::reply(pkt.id, n as isize, &[]);
            }
            (OP_FSTAT, Node::Port(_)) => {
                let st = Stat { kind: KIND_CHAR, mode: 0o660, nlink: 1, ..Stat::default() };
                scheme::reply(pkt.id, 0, stat_bytes(&st));
            }
            (OP_FSYNC, _) => scheme::reply(pkt.id, 0, &[]),
            (OP_CALL, Node::Port(p)) => {
                let u = &mut self.uarts[*p];
                match pkt.arg0 {
                    CALL_GET_BAUD => scheme::reply(pkt.id, 0, &u.baud.to_le_bytes()),
                    CALL_SET_BAUD if len >= 4 => {
                        let baud = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]);
                        let ok = u.set_baud(baud);
                        scheme::reply(pkt.id, if ok { 0 } else { Error::Invalid.code() }, &[]);
                    }
                    _ => scheme::reply(pkt.id, Error::NoSys.code(), &[]),
                }
            }
            _ => scheme::reply(pkt.id, Error::NoSys.code(), &[]),
        }
    }

    fn service(&mut self) {
        for (p, u) in self.uarts.iter_mut().enumerate() {
            while !u.rx.is_empty() && !self.reads[p].is_empty() {
                let w = self.reads[p].remove(0);
                let out = take(u, w.len);
                scheme::reply(w.id, out.len() as isize, &out);
            }
        }
    }
}

fn take(u: &mut Uart, len: usize) -> Vec<u8> {
    let n = len.min(u.rx.len());
    u.rx.drain(..n).collect()
}

fn main() {
    let uarts: Vec<Uart> = PORTS.iter().filter_map(|&(n, b, i)| Uart::probe(n, b, i)).collect();
    if uarts.is_empty() {
        println!("[seriald] brak portów szeregowych poza konsolą jądra (COM1)");
        return;
    }
    let mut mask = 0u32;
    for u in uarts.iter() {
        if mask & (1 << u.irq) == 0 && hw::irq_claim(u.irq) {
            mask |= 1 << u.irq;
        }
        println!("[seriald] {}", u.status().trim_end());
    }
    let Ok(id) = scheme::create("serial") else {
        println!("[seriald] schemat serial jest zajęty");
        return;
    };
    let n = uarts.len();
    let mut d = Daemon { uarts, handles: BTreeMap::new(), next: 0, reads: (0..n).map(|_| Vec::new()).collect(), buf: vec![0; BUFFER] };
    loop {
        let mut busy = false;
        loop {
            let mut pkt = Packet::default();
            if scheme::recv(id, &mut pkt, &mut d.buf, true) < 0 {
                break;
            }
            d.handle(&pkt);
            busy = true;
        }
        for u in d.uarts.iter_mut() {
            u.drain();
        }
        d.service();
        if !busy {
            hw::irq_wait(mask, IDLE_NS);
        }
    }
}
