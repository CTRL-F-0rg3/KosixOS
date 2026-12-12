use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec;
use alloc::vec::Vec;

use rt::fs::{Error, File, KIND_CHAR, Stat};
use rt::scheme::{self, OP_CALL, OP_CLOSE, OP_FSTAT, OP_FSYNC, OP_OPEN, OP_READ, OP_WRITE, Packet};
use vise::global::Global;

const TCGETS: u64 = 0x5401;
const TCSETS: u64 = 0x5402;
const TCSETSW: u64 = 0x5403;
const TCSETSF: u64 = 0x5404;
const TIOCGWINSZ: u64 = 0x5413;
const TIOCSPGRP: u64 = 0x5410;
const TIOCGPGRP: u64 = 0x540F;
const FIONREAD: u64 = 0x541B;
const KCALL_POLL: u64 = 0x4B50;

const POLLIN: i32 = 1;
const POLLOUT: i32 = 4;
const POLLHUP: i32 = 16;

const ICRNL: u32 = 0x100;
const OPOST: u32 = 1;
const ONLCR: u32 = 4;
const ISIG: u32 = 1;
const ICANON: u32 = 2;
const ECHO: u32 = 8;
const ECHOCTL: u32 = 0x200;

const VINTR: usize = 0;
const VQUIT: usize = 1;
const VERASE: usize = 2;
const VKILL: usize = 3;
const VEOF: usize = 4;
const VTIME: usize = 5;
const VMIN: usize = 6;

const SIGINT: i32 = 2;
const SIGQUIT: i32 = 3;
const SIGHUP: i32 = 1;

const OUTPUT_LIMIT: usize = 256 * 1024;

#[derive(Clone, Copy)]
struct Termios {
    iflag: u32,
    oflag: u32,
    cflag: u32,
    lflag: u32,
    line: u8,
    cc: [u8; 19],
}

impl Default for Termios {
    fn default() -> Self {
        let mut cc = [0u8; 19];
        cc[..17].copy_from_slice(&[3, 0x1c, 0x7f, 0x15, 4, 0, 1, 0, 0x11, 0x13, 0x1a, 0, 0x12, 0x0f, 0x17, 0x16, 0]);
        Termios { iflag: 0x4500, oflag: OPOST | ONLCR, cflag: 0xbf, lflag: 0x8a3b, line: 0, cc }
    }
}

impl Termios {
    fn to_bytes(self) -> [u8; 36] {
        let mut b = [0u8; 36];
        b[0..4].copy_from_slice(&self.iflag.to_le_bytes());
        b[4..8].copy_from_slice(&self.oflag.to_le_bytes());
        b[8..12].copy_from_slice(&self.cflag.to_le_bytes());
        b[12..16].copy_from_slice(&self.lflag.to_le_bytes());
        b[16] = self.line;
        b[17..36].copy_from_slice(&self.cc);
        b
    }

    fn from_bytes(b: &[u8]) -> Option<Termios> {
        if b.len() < 36 {
            return None;
        }
        let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let mut cc = [0u8; 19];
        cc.copy_from_slice(&b[17..36]);
        Some(Termios { iflag: word(0), oflag: word(4), cflag: word(8), lflag: word(12), line: b[16], cc })
    }

    fn canonical(&self) -> bool {
        self.lflag & ICANON != 0
    }
}

struct Waiter {
    id: u64,
    len: usize,
    events: i32,
    deadline: Option<u64>,
}

struct Session {
    termios: Termios,
    cols: u16,
    rows: u16,
    input: VecDeque<u8>,
    line: Vec<u8>,
    eof: bool,
    output: Vec<u8>,
    reads: Vec<Waiter>,
    polls: Vec<Waiter>,
    pid: Option<usize>,
    fg: Option<usize>,
    exit: Option<i32>,
    detached: bool,
    open: bool,
}

impl Session {
    fn new(cols: u16, rows: u16) -> Self {
        Session {
            termios: Termios::default(),
            cols,
            rows,
            input: VecDeque::new(),
            line: Vec::new(),
            eof: false,
            output: Vec::new(),
            reads: Vec::new(),
            polls: Vec::new(),
            pid: None,
            fg: None,
            exit: None,
            detached: false,
            open: false,
        }
    }

    fn readable(&self) -> usize {
        if self.termios.canonical() {
            match self.input.iter().position(|&b| b == b'\n') {
                Some(i) => i + 1,
                None if self.eof => self.input.len(),
                None => 0,
            }
        } else {
            self.input.len()
        }
    }

    fn ready(&self) -> bool {
        self.readable() > 0 || self.eof || self.detached
    }

    fn revents(&self, events: i32) -> i32 {
        let mut r = events & POLLOUT;
        if self.ready() {
            r |= events & POLLIN;
        }
        if self.detached {
            r |= POLLHUP;
        }
        r
    }

    fn emit(&mut self, data: &[u8]) {
        if self.output.len() > OUTPUT_LIMIT {
            return;
        }
        if self.termios.oflag & OPOST != 0 && self.termios.oflag & ONLCR != 0 {
            for &b in data {
                if b == b'\n' {
                    self.output.push(b'\r');
                }
                self.output.push(b);
            }
        } else {
            self.output.extend_from_slice(data);
        }
    }

    fn echo(&mut self, b: u8) {
        if self.termios.lflag & ECHO == 0 {
            return;
        }
        match b {
            b'\n' => self.output.extend_from_slice(b"\r\n"),
            b'\t' => self.output.push(b),
            0..=0x1f | 0x7f if self.termios.lflag & ECHOCTL != 0 => {
                self.output.push(b'^');
                self.output.push(if b == 0x7f { b'?' } else { b + 0x40 });
            }
            _ => self.output.push(b),
        }
    }

    fn erase(&mut self) {
        let Some(b) = self.line.pop() else { return };
        while self.line.last().is_some_and(|c| c & 0xc0 == 0x80) && b & 0xc0 == 0x80 {
            self.line.pop();
        }
        if self.termios.lflag & ECHO != 0 {
            let w = if b < 0x20 && self.termios.lflag & ECHOCTL != 0 { 2 } else { 1 };
            for _ in 0..w {
                self.output.extend_from_slice(b"\x08 \x08");
            }
        }
    }

    fn feed(&mut self, data: &[u8]) -> Option<i32> {
        let t = self.termios;
        let mut signal = None;
        for &raw in data {
            let b = if raw == b'\r' && t.iflag & ICRNL != 0 { b'\n' } else { raw };
            if t.lflag & ISIG != 0 && (b == t.cc[VINTR] || b == t.cc[VQUIT]) && b != 0 {
                signal = Some(if b == t.cc[VINTR] { SIGINT } else { SIGQUIT });
                self.line.clear();
                self.input.clear();
                self.echo(b);
                continue;
            }
            if !t.canonical() {
                self.input.push_back(b);
                self.echo(b);
                continue;
            }
            if b == t.cc[VERASE] || b == 0x08 {
                self.erase();
            } else if b == t.cc[VKILL] {
                while !self.line.is_empty() {
                    self.erase();
                }
            } else if b == t.cc[VEOF] {
                if self.line.is_empty() {
                    self.eof = true;
                } else {
                    self.input.extend(self.line.drain(..));
                }
            } else if b == b'\n' {
                self.line.push(b);
                self.input.extend(self.line.drain(..));
                self.echo(b);
            } else {
                self.line.push(b);
                self.echo(b);
            }
        }
        signal
    }

    fn take(&mut self, len: usize) -> Vec<u8> {
        let n = self.readable().min(len);
        if n == 0 && self.eof {
            self.eof = false;
        }
        self.input.drain(..n).collect()
    }

    fn untake(&mut self, bytes: Vec<u8>) {
        for b in bytes.into_iter().rev() {
            self.input.push_front(b);
        }
    }

    fn noncanonical_now(&self) -> bool {
        !self.termios.canonical() && self.termios.cc[VMIN] == 0 && self.termios.cc[VTIME] == 0
    }
}

pub struct Hub {
    scheme: u64,
    sessions: BTreeMap<usize, Session>,
    next: usize,
    buf: Vec<u8>,
}

static HUB: Global<Hub> = Global::new();

fn hub() -> Option<&'static mut Hub> {
    HUB.get()
}

pub fn init(name: &str) -> bool {
    match scheme::create(name) {
        Ok(id) => {
            HUB.set(Hub { scheme: id, sessions: BTreeMap::new(), next: 1, buf: vec![0; 64 * 1024] });
            true
        }
        Err(_) => false,
    }
}

pub fn create(cols: u16, rows: u16) -> Option<usize> {
    let h = hub()?;
    let id = h.next;
    h.next += 1;
    h.sessions.insert(id, Session::new(cols, rows));
    Some(id)
}

pub fn spawn(id: usize, image: &[u8], args: &[&str], env: &[&str]) -> Result<usize, Error> {
    let h = hub().ok_or(Error::NoScheme)?;
    let fd = scheme::handle_fd(h.scheme, id)?;
    let file = File::from_raw(fd);
    let s = h.sessions.get_mut(&id).ok_or(Error::BadHandle)?;
    s.open = true;
    let pid = rt::proc::spawn(image, args, env, Some([fd as i32; 3]));
    drop(file);
    let pid = pid?;
    s.pid = Some(pid);
    Ok(pid)
}

pub fn input(id: usize, data: &[u8]) {
    let Some(h) = hub() else { return };
    let Some(s) = h.sessions.get_mut(&id) else { return };
    if let Some(sig) = s.feed(data)
        && let Some(pid) = s.fg.or(s.pid)
        && s.exit.is_none()
    {
        let _ = rt::proc::kill(pid, 128 + sig);
    }
    h.service(id, rt::time::now_ms());
}

pub fn inject(id: usize, data: &[u8]) {
    let Some(h) = hub() else { return };
    let Some(s) = h.sessions.get_mut(&id) else { return };
    s.input.extend(data.iter().copied());
    h.service(id, rt::time::now_ms());
}

pub fn take_output(id: usize) -> Vec<u8> {
    hub().and_then(|h| h.sessions.get_mut(&id)).map(|s| core::mem::take(&mut s.output)).unwrap_or_default()
}

pub fn resize(id: usize, cols: u16, rows: u16) {
    if let Some(s) = hub().and_then(|h| h.sessions.get_mut(&id)) {
        s.cols = cols;
        s.rows = rows;
    }
}

pub fn exit_code(id: usize) -> Option<i32> {
    let s = hub()?.sessions.get(&id)?;
    match (s.exit, s.pid) {
        (Some(c), _) => Some(c),
        (None, None) => Some(-1),
        _ => None,
    }
}

pub fn close(id: usize) {
    let Some(h) = hub() else { return };
    let Some(s) = h.sessions.get_mut(&id) else { return };
    if let (Some(pid), None) = (s.pid, s.exit) {
        let _ = rt::proc::kill(pid, 128 + SIGHUP);
    }
    s.detached = true;
    h.service(id, rt::time::now_ms());
    if let Some(s) = h.sessions.get(&id)
        && !s.open
    {
        h.sessions.remove(&id);
    }
}

pub fn pump(now: u64) -> bool {
    let Some(h) = hub() else { return false };
    let mut activity = false;
    loop {
        let mut pkt = Packet::default();
        let r = scheme::recv(h.scheme, &mut pkt, &mut h.buf, true);
        if r < 0 {
            break;
        }
        activity = true;
        h.handle(&pkt, now);
    }
    while let Ok(Some(exit)) = rt::proc::wait(None, true) {
        if let Some(s) = h.sessions.values_mut().find(|s| s.pid == Some(exit.pid)) {
            s.exit = Some(exit.code);
            activity = true;
        }
    }
    let ids: Vec<usize> = h.sessions.keys().copied().collect();
    for id in ids {
        if h.service(id, now) {
            activity = true;
        }
    }
    h.sessions.retain(|_, s| s.open || !s.detached);
    activity
}

pub fn next_deadline(now: u64) -> Option<u64> {
    let h = hub()?;
    let mut best: Option<u64> = None;
    for s in h.sessions.values() {
        for w in &s.polls {
            if let Some(d) = w.deadline {
                best = Some(best.map_or(d, |b| b.min(d)));
            }
        }
        if s.pid.is_some() && s.exit.is_none() {
            best = Some(best.map_or(now + 250, |b| b.min(now + 250)));
        }
    }
    best
}

impl Hub {
    fn handle(&mut self, pkt: &Packet, now: u64) {
        let id = pkt.handle as usize;
        let data_len = (pkt.len as usize).min(self.buf.len());
        let Some(s) = self.sessions.get_mut(&id) else {
            if pkt.op != OP_CLOSE {
                scheme::reply(pkt.id, if pkt.op == OP_OPEN { Error::NotFound.code() } else { Error::BadHandle.code() }, &[]);
            }
            return;
        };
        match pkt.op {
            OP_READ => {
                if s.detached {
                    scheme::reply(pkt.id, 0, &[]);
                } else if s.ready() || s.noncanonical_now() {
                    let out = s.take(pkt.len as usize);
                    scheme::reply(pkt.id, out.len() as isize, &out);
                } else {
                    s.reads.push(Waiter { id: pkt.id, len: pkt.len as usize, events: 0, deadline: None });
                }
            }
            OP_WRITE => {
                let data = &self.buf[..data_len];
                s.emit(data);
                scheme::reply(pkt.id, data_len as isize, &[]);
            }
            OP_CLOSE => {
                s.open = false;
            }
            OP_FSTAT => {
                let st = Stat { kind: KIND_CHAR, mode: 0o620, nlink: 1, ..Stat::default() };
                let bytes = unsafe { core::slice::from_raw_parts(&st as *const Stat as *const u8, core::mem::size_of::<Stat>()) };
                scheme::reply(pkt.id, 0, bytes);
            }
            OP_FSYNC => scheme::reply(pkt.id, 0, &[]),
            OP_CALL => {
                let data = &self.buf[..data_len];
                match pkt.arg0 {
                    TCGETS => scheme::reply(pkt.id, 0, &s.termios.to_bytes()),
                    TCSETS | TCSETSW | TCSETSF => match Termios::from_bytes(data) {
                        Some(t) => {
                            if pkt.arg0 == TCSETSF {
                                s.input.clear();
                                s.line.clear();
                            }
                            if !t.canonical() && s.termios.canonical() {
                                s.input.extend(s.line.drain(..));
                            }
                            s.termios = t;
                            scheme::reply(pkt.id, 0, &[]);
                        }
                        None => scheme::reply(pkt.id, Error::Invalid.code(), &[]),
                    },
                    TIOCGWINSZ => {
                        let mut w = [0u8; 8];
                        w[0..2].copy_from_slice(&s.rows.to_le_bytes());
                        w[2..4].copy_from_slice(&s.cols.to_le_bytes());
                        scheme::reply(pkt.id, 0, &w);
                    }
                    TIOCSPGRP if data.len() >= 4 => {
                        let pid = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                        s.fg = (pid > 0).then_some(pid as usize);
                        scheme::reply(pkt.id, 0, &[]);
                    }
                    TIOCGPGRP => {
                        let pid = s.fg.or(s.pid).unwrap_or(0) as i32;
                        scheme::reply(pkt.id, 0, &pid.to_le_bytes());
                    }
                    FIONREAD => scheme::reply(pkt.id, 0, &(s.readable() as i32).to_le_bytes()),
                    KCALL_POLL if data.len() >= 8 => {
                        let events = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                        let timeout = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
                        let r = s.revents(events);
                        if r != 0 || timeout == 0 {
                            scheme::reply(pkt.id, r as isize, &[]);
                        } else {
                            let deadline = (timeout > 0).then(|| now + timeout as u64);
                            s.polls.push(Waiter { id: pkt.id, len: 0, events, deadline });
                        }
                    }
                    _ => scheme::reply(pkt.id, Error::NoSys.code(), &[]),
                }
            }
            _ => scheme::reply(pkt.id, Error::NoSys.code(), &[]),
        }
    }

    fn service(&mut self, id: usize, now: u64) -> bool {
        let Some(s) = self.sessions.get_mut(&id) else { return false };
        let mut done = false;
        while !s.reads.is_empty() && (s.ready() || s.detached) {
            let w = s.reads.remove(0);
            let out = if s.detached { Vec::new() } else { s.take(w.len) };
            if !scheme::deliver(w.id, out.len() as isize, &out) {
                s.untake(out);
            }
            done = true;
        }
        let mut i = 0;
        while i < s.polls.len() {
            let r = s.revents(s.polls[i].events);
            if r != 0 || s.polls[i].deadline.is_some_and(|d| now >= d) {
                let w = s.polls.remove(i);
                scheme::reply(w.id, r as isize, &[]);
                done = true;
            } else {
                i += 1;
            }
        }
        done || !s.output.is_empty()
    }
}
