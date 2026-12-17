#![no_std]
#![no_main]

extern crate alloc;

mod pipe;

use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use rt::fs::{Error, KIND_FIFO, KIND_SOCKET, Result, Stat};
use rt::println;
use rt::scheme::{self, Handles, OP_CALL, OP_CLOSE, OP_FSTAT, OP_FSYNC, OP_OPEN, OP_READ, OP_WRITE, Packet};

use pipe::Pipe;

rt::entry!(main);

const KCALL_POLL: u64 = 0x4B50;
const CALL_PIPE_ID: u64 = 0x5049;
const FIONREAD: u64 = 0x541B;
// AF_UNIX sockets (musl overlay unix.c)
const CALL_UNIX_BIND: u64 = 0x5501;
const CALL_UNIX_LISTEN: u64 = 0x5502;
const CALL_UNIX_ACCEPT: u64 = 0x5503;
const CALL_UNIX_CONNECT: u64 = 0x5504;
const CALL_SENDMSG: u64 = 0x5505;
const CALL_RECVMSG: u64 = 0x5506;
const BUFFER: usize = 128 * 1024;

/// One open handle: it reads from `input` and writes to `output`. A pipe end
/// has only one of them, a socket pair end has both, a fresh AF_UNIX
/// socket none until it connects, a listening one has `listener`.
#[derive(Clone, Copy, Default)]
struct End {
    input: Option<usize>,
    output: Option<usize>,
    listener: Option<usize>,
}

/// A bound AF_UNIX name; connections wait in `queue` as the lower pipe id
/// of their pair until accepted.
struct Listener {
    name: String,
    queue: VecDeque<usize>,
}

impl End {
    fn pipes(self) -> impl Iterator<Item = usize> {
        self.input.into_iter().chain(self.output)
    }
}

enum Wait {
    Read { len: usize, message: bool, nonblock: bool },
    Write { data: Vec<u8>, done: usize, tokens: Option<Vec<u64>> },
    Accept { nonblock: bool },
    Poll { events: i32, deadline: Option<u64> },
}

struct Waiter {
    request: u64,
    end: End,
    wait: Wait,
}

struct Daemon {
    scheme: u64,
    pipes: BTreeMap<usize, Pipe>,
    next_pipe: usize,
    ends: Handles<End>,
    waiters: Vec<Waiter>,
    listeners: BTreeMap<usize, Listener>,
    next_listener: usize,
}

fn now_ms() -> u64 {
    rt::time::now_ns() / 1_000_000
}

fn reply(request: u64, result: Result<usize>, data: &[u8]) {
    let code = match result {
        Ok(n) => n as isize,
        Err(e) => e.code(),
    };
    scheme::reply(request, code, data);
}

fn int_at(data: &[u8], at: usize) -> i32 {
    data.get(at..at + 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl Daemon {
    fn new(scheme: u64) -> Self {
        Daemon {
            scheme,
            pipes: BTreeMap::new(),
            next_pipe: 1,
            ends: Handles::default(),
            waiters: Vec::new(),
            listeners: BTreeMap::new(),
            next_listener: 1,
        }
    }

    fn new_pipe(&mut self) -> usize {
        let id = self.next_pipe;
        self.next_pipe += 1;
        self.pipes.insert(id, Pipe::default());
        id
    }

    /// A socket pair is two pipes with consecutive ids: the first end reads
    /// the lower one, its peer reads the higher one.
    fn new_pair(&mut self) -> End {
        let input = self.new_pipe();
        let output = self.new_pipe();
        End { input: Some(input), output: Some(output), listener: None }
    }

    fn attach(&mut self, end: End) -> Result<usize> {
        if end.pipes().any(|id| !self.pipes.contains_key(&id)) {
            return Err(Error::NotFound);
        }
        if let Some(pipe) = end.input.and_then(|id| self.pipes.get_mut(&id)) {
            pipe.readers += 1;
        }
        if let Some(pipe) = end.output.and_then(|id| self.pipes.get_mut(&id)) {
            pipe.writers += 1;
        }
        Ok(self.ends.insert(end))
    }

    fn open(&mut self, path: &str) -> Result<usize> {
        let path = path.trim_matches('/');
        let end = match path {
            "new" => End { input: Some(self.new_pipe()), output: None, listener: None },
            "pair" => self.new_pair(),
            "socket" => End::default(),
            _ => {
                let (id, kind) = path.split_once('/').ok_or(Error::NotFound)?;
                let id: usize = id.parse().map_err(|_| Error::NotFound)?;
                match kind {
                    "read" => End { input: Some(id), output: None, listener: None },
                    "write" => End { input: None, output: Some(id), listener: None },
                    "peer" => End { input: Some(id + 1), output: Some(id), listener: None },
                    "accepted" => {
                        let end = End { input: Some(id + 1), output: Some(id), listener: None };
                        if end.pipes().any(|p| !self.pipes.contains_key(&p)) {
                            return Err(Error::NotFound);
                        }
                        return Ok(self.ends.insert(end));
                    }
                    _ => return Err(Error::NotFound),
                }
            }
        };
        self.attach(end)
    }

    fn close(&mut self, handle: usize) {
        let Ok(end) = self.ends.remove(handle) else { return };
        if let Some(l) = end.listener.and_then(|l| self.listeners.remove(&l)) {
            for a in l.queue {
                self.release(End { input: Some(a + 1), output: Some(a), listener: None });
            }
        }
        self.release(end);
    }

    fn release(&mut self, end: End) {
        for id in end.pipes() {
            let Some(pipe) = self.pipes.get_mut(&id) else { continue };
            if end.input == Some(id) {
                pipe.readers -= 1;
            }
            if end.output == Some(id) {
                pipe.writers -= 1;
            }
            if pipe.unused() {
                self.pipes.remove(&id);
            }
        }
    }

    fn end(&mut self, handle: u64) -> Result<End> {
        self.ends.get(handle as usize).copied()
    }

    fn handle(&mut self, pkt: &Packet, data: &[u8]) {
        if pkt.op == OP_OPEN {
            let result = core::str::from_utf8(data).map_err(|_| Error::Invalid).and_then(|p| self.open(p));
            reply(pkt.id, result, &[]);
            return;
        }
        if pkt.op == OP_CLOSE {
            self.close(pkt.handle as usize);
            if pkt.pid != 0 {
                reply(pkt.id, Ok(0), &[]);
            }
            return;
        }
        let end = match self.end(pkt.handle) {
            Ok(end) => end,
            Err(e) => return reply(pkt.id, Err(e), &[]),
        };
        let wait = match pkt.op {
            OP_READ if end.input.is_some() => Wait::Read { len: pkt.len as usize, message: false, nonblock: false },
            OP_WRITE if end.output.is_some() => Wait::Write { data: data.to_vec(), done: 0, tokens: None },
            OP_CALL if pkt.arg0 == CALL_UNIX_ACCEPT && end.listener.is_some() => Wait::Accept { nonblock: int_at(data, 0) != 0 },
            OP_CALL if pkt.arg0 == CALL_RECVMSG && end.input.is_some() => {
                Wait::Read { len: int_at(data, 0).max(0) as usize, message: true, nonblock: int_at(data, 4) != 0 }
            }
            OP_CALL if pkt.arg0 == CALL_SENDMSG && end.output.is_some() => {
                let count = int_at(data, 0).clamp(0, 64) as usize;
                let at = 8 + count * 8;
                let tokens = (0..count).map(|i| u64::from_le_bytes(data[8 + i * 8..16 + i * 8].try_into().unwrap_or([0; 8]))).collect();
                Wait::Write { data: data.get(at..).unwrap_or(&[]).to_vec(), done: 0, tokens: Some(tokens) }
            }
            OP_CALL if matches!(pkt.arg0, CALL_UNIX_BIND | CALL_UNIX_CONNECT) => return self.unix_name(pkt, data),
            OP_CALL if pkt.arg0 == CALL_UNIX_LISTEN => return reply(pkt.id, if end.listener.is_some() { Ok(0) } else { Err(Error::Invalid) }, &[]),
            OP_CALL if pkt.arg0 == KCALL_POLL => {
                let timeout = int_at(data, 4);
                let deadline = match timeout {
                    0 => Some(0),
                    t if t > 0 => Some(now_ms() + t as u64),
                    _ => None,
                };
                Wait::Poll { events: int_at(data, 0), deadline }
            }
            OP_CALL => return self.call(pkt, end),
            OP_FSTAT => return self.fstat(pkt, end),
            OP_FSYNC => return reply(pkt.id, Ok(0), &[]),
            _ => return reply(pkt.id, Err(Error::BadHandle), &[]),
        };
        self.waiters.push(Waiter { request: pkt.id, end, wait });
    }

    /// bind() names a fresh socket, connect() pairs it with a listener.
    fn unix_name(&mut self, pkt: &Packet, data: &[u8]) {
        let result = self.unix_name_inner(pkt, data);
        reply(pkt.id, result, &[]);
    }

    fn unix_name_inner(&mut self, pkt: &Packet, data: &[u8]) -> Result<usize> {
        let name = core::str::from_utf8(data).map_err(|_| Error::Invalid)?.trim_end_matches('\0');
        let end = self.end(pkt.handle)?;
        if end.input.is_some() || end.output.is_some() || end.listener.is_some() || name.is_empty() {
            return Err(Error::Invalid);
        }
        let listener = self.listeners.iter().find(|(_, l)| l.name == name).map(|(id, _)| *id);
        if pkt.arg0 == CALL_UNIX_BIND {
            if listener.is_some() {
                return Err(Error::Exists);
            }
            let id = self.next_listener;
            self.next_listener += 1;
            self.listeners.insert(id, Listener { name: name.into(), queue: VecDeque::new() });
            self.ends.get(pkt.handle as usize)?.listener = Some(id);
            return Ok(0);
        }
        let listener = listener.ok_or(Error::NotFound)?;
        let pair = self.new_pair();
        let (a, b) = (pair.input.unwrap_or(0), pair.output.unwrap_or(0));
        // both sides count from the start (the acceptor's side is held
        // for it), so neither sees a hang-up while the connection waits
        if let Some(p) = self.pipes.get_mut(&a) {
            p.readers += 1;
            p.writers += 1;
        }
        if let Some(p) = self.pipes.get_mut(&b) {
            p.writers += 1;
            p.readers += 1;
        }
        *self.ends.get(pkt.handle as usize)? = pair;
        if let Some(l) = self.listeners.get_mut(&listener) {
            l.queue.push_back(a);
        }
        Ok(0)
    }

    fn call(&mut self, pkt: &Packet, end: End) {
        match pkt.arg0 {
            CALL_PIPE_ID => reply(pkt.id, end.input.or(end.output).ok_or(Error::BadHandle), &[]),
            FIONREAD => {
                let queued = end.input.and_then(|id| self.pipes.get(&id)).map_or(0, Pipe::len);
                reply(pkt.id, Ok(0), &(queued as i32).to_le_bytes());
            }
            _ => reply(pkt.id, Err(Error::NoSys), &[]),
        }
    }

    fn fstat(&mut self, pkt: &Packet, end: End) {
        let kind = if end.input.is_some() != end.output.is_some() { KIND_FIFO } else { KIND_SOCKET };
        let st = Stat { kind, mode: 0o600, nlink: 1, ..Stat::default() };
        let bytes = unsafe { core::slice::from_raw_parts(&st as *const Stat as *const u8, core::mem::size_of::<Stat>()) };
        reply(pkt.id, Ok(0), bytes);
    }

    fn try_finish(pipes: &mut BTreeMap<usize, Pipe>, listeners: &mut BTreeMap<usize, Listener>, w: &mut Waiter, now: u64) -> bool {
        if w.end.pipes().any(|id| !pipes.contains_key(&id)) {
            reply(w.request, Err(Error::BadHandle), &[]);
            return true;
        }
        match &mut w.wait {
            Wait::Read { len, message, nonblock } => {
                let Some(pipe) = w.end.input.and_then(|id| pipes.get_mut(&id)) else {
                    reply(w.request, Err(Error::BadHandle), &[]);
                    return true;
                };
                if pipe.is_empty() && pipe.writers > 0 {
                    if *nonblock {
                        reply(w.request, Err(Error::Busy), &[]);
                        return true;
                    }
                    return false;
                }
                let mut out = Vec::new();
                if *message {
                    let tokens = pipe.pop_message(*len, &mut out);
                    let mut msg = Vec::with_capacity(8 + tokens.len() * 8 + out.len());
                    msg.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
                    msg.extend_from_slice(&(out.len() as u32).to_le_bytes());
                    tokens.iter().for_each(|t| msg.extend_from_slice(&t.to_le_bytes()));
                    msg.extend_from_slice(&out);
                    reply(w.request, Ok(out.len()), &msg);
                    return true;
                }
                pipe.pop(*len, &mut out);
                if !scheme::deliver(w.request, out.len() as isize, &out) {
                    pipe.unpop(&out);
                }
                true
            }
            Wait::Accept { nonblock } => {
                let Some(l) = w.end.listener.and_then(|id| listeners.get_mut(&id)) else {
                    reply(w.request, Err(Error::BadHandle), &[]);
                    return true;
                };
                match l.queue.pop_front() {
                    Some(pair) => reply(w.request, Ok(pair), &[]),
                    None if *nonblock => reply(w.request, Err(Error::Busy), &[]),
                    None => return false,
                }
                true
            }
            Wait::Write { data, done, tokens } => {
                let Some(pipe) = w.end.output.and_then(|id| pipes.get_mut(&id)) else {
                    reply(w.request, Err(Error::BadHandle), &[]);
                    return true;
                };
                if pipe.readers == 0 {
                    reply(w.request, if *done > 0 { Ok(*done) } else { Err(Error::BrokenPipe) }, &[]);
                    return true;
                }
                if let Some(t) = tokens.take_if(|_| pipe.space() > 0) {
                    pipe.attach(t);
                }
                *done += pipe.push(&data[*done..]);
                if *done < data.len() {
                    return false;
                }
                reply(w.request, Ok(*done), &[]);
                true
            }
            Wait::Poll { events, deadline } => {
                let readable = w.end.input.and_then(|id| pipes.get(&id)).map_or(0, |p| p.read_events(*events));
                let writable = w.end.output.and_then(|id| pipes.get(&id)).map_or(0, |p| p.write_events(*events));
                let pending = w.end.listener.and_then(|id| listeners.get(&id)).is_some_and(|l| !l.queue.is_empty());
                let ready = readable | writable | if pending { *events & pipe::POLLIN } else { 0 };
                if ready == 0 && deadline.is_none_or(|d| now < d) {
                    return false;
                }
                reply(w.request, Ok(ready as usize), &[]);
                true
            }
        }
    }

    fn service(&mut self) {
        let now = now_ms();
        loop {
            let before = self.waiters.len();
            let (pipes, listeners) = (&mut self.pipes, &mut self.listeners);
            self.waiters.retain_mut(|w| !Self::try_finish(pipes, listeners, w, now));
            if self.waiters.len() == before {
                break;
            }
        }
    }

    fn has_deadline(&self) -> bool {
        self.waiters.iter().any(|w| matches!(w.wait, Wait::Poll { deadline: Some(_), .. }))
    }

    fn run(&mut self) -> ! {
        let mut buf = vec![0u8; BUFFER];
        loop {
            let timed = self.has_deadline();
            let mut pkt = Packet::default();
            if scheme::recv(self.scheme, &mut pkt, &mut buf, timed) >= 0 {
                let len = if pkt.op == OP_READ { 0 } else { (pkt.len as usize).min(buf.len()) };
                self.handle(&pkt, &buf[..len]);
            } else if timed {
                rt::time::sleep_ms(1);
            }
            self.service();
        }
    }
}

fn main() -> i32 {
    let scheme = match scheme::create("pipe") {
        Ok(id) => id,
        Err(e) => {
            println!("piped: nie można zarejestrować schematu pipe: {}", e.message());
            return 1;
        }
    };
    Daemon::new(scheme).run()
}
