#![no_std]
#![no_main]

extern crate alloc;

mod pipe;

use alloc::collections::BTreeMap;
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
const BUFFER: usize = 128 * 1024;

/// One open handle: it reads from `input` and writes to `output`. A pipe end
/// has only one of them, a socket pair end has both.
#[derive(Clone, Copy, Default)]
struct End {
    input: Option<usize>,
    output: Option<usize>,
}

impl End {
    fn pipes(self) -> impl Iterator<Item = usize> {
        self.input.into_iter().chain(self.output)
    }
}

enum Wait {
    Read { len: usize },
    Write { data: Vec<u8>, done: usize },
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
        Daemon { scheme, pipes: BTreeMap::new(), next_pipe: 1, ends: Handles::default(), waiters: Vec::new() }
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
        End { input: Some(input), output: Some(output) }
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
            "new" => End { input: Some(self.new_pipe()), output: None },
            "pair" => self.new_pair(),
            _ => {
                let (id, kind) = path.split_once('/').ok_or(Error::NotFound)?;
                let id: usize = id.parse().map_err(|_| Error::NotFound)?;
                match kind {
                    "read" => End { input: Some(id), output: None },
                    "write" => End { input: None, output: Some(id) },
                    "peer" => End { input: Some(id + 1), output: Some(id) },
                    _ => return Err(Error::NotFound),
                }
            }
        };
        self.attach(end)
    }

    fn close(&mut self, handle: usize) {
        let Ok(end) = self.ends.remove(handle) else { return };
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
            OP_READ if end.input.is_some() => Wait::Read { len: pkt.len as usize },
            OP_WRITE if end.output.is_some() => Wait::Write { data: data.to_vec(), done: 0 },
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
        let kind = if end.input.is_some() && end.output.is_some() { KIND_SOCKET } else { KIND_FIFO };
        let st = Stat { kind, mode: 0o600, nlink: 1, ..Stat::default() };
        let bytes = unsafe { core::slice::from_raw_parts(&st as *const Stat as *const u8, core::mem::size_of::<Stat>()) };
        reply(pkt.id, Ok(0), bytes);
    }

    fn try_finish(pipes: &mut BTreeMap<usize, Pipe>, w: &mut Waiter, now: u64) -> bool {
        if w.end.pipes().any(|id| !pipes.contains_key(&id)) {
            reply(w.request, Err(Error::BadHandle), &[]);
            return true;
        }
        match &mut w.wait {
            Wait::Read { len } => {
                let Some(pipe) = w.end.input.and_then(|id| pipes.get_mut(&id)) else {
                    reply(w.request, Err(Error::BadHandle), &[]);
                    return true;
                };
                if pipe.is_empty() && pipe.writers > 0 {
                    return false;
                }
                let mut out = Vec::new();
                pipe.pop(*len, &mut out);
                if !scheme::deliver(w.request, out.len() as isize, &out) {
                    pipe.unpop(&out);
                }
                true
            }
            Wait::Write { data, done } => {
                let Some(pipe) = w.end.output.and_then(|id| pipes.get_mut(&id)) else {
                    reply(w.request, Err(Error::BadHandle), &[]);
                    return true;
                };
                if pipe.readers == 0 {
                    reply(w.request, if *done > 0 { Ok(*done) } else { Err(Error::BrokenPipe) }, &[]);
                    return true;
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
                let ready = readable | writable;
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
            let pipes = &mut self.pipes;
            self.waiters.retain_mut(|w| !Self::try_finish(pipes, w, now));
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
