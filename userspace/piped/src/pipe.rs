use alloc::collections::VecDeque;
use alloc::vec::Vec;

pub const CAPACITY: usize = 64 * 1024;

pub const POLLIN: i32 = 1;
pub const POLLOUT: i32 = 4;
pub const POLLERR: i32 = 8;
pub const POLLHUP: i32 = 16;

#[derive(Default)]
pub struct Pipe {
    data: VecDeque<u8>,
    pub readers: usize,
    pub writers: usize,
    /// Open files passed with SCM_RIGHTS: stream position of the first
    /// byte they came with, and their kernel parcel tokens.
    marks: VecDeque<(u64, Vec<u64>)>,
    written: u64,
    taken: u64,
}

impl Pipe {
    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn space(&self) -> usize {
        CAPACITY - self.data.len()
    }

    pub fn push(&mut self, bytes: &[u8]) -> usize {
        let n = bytes.len().min(self.space());
        self.data.extend(&bytes[..n]);
        self.written += n as u64;
        n
    }

    /// Files ride on the next byte written.
    pub fn attach(&mut self, tokens: Vec<u64>) {
        self.marks.push_back((self.written, tokens));
    }

    /// Reads up to `max` bytes, never past the start of the next message
    /// that carries files. Files attached to the first byte are returned
    /// (a plain read drops them).
    pub fn pop_message(&mut self, max: usize, out: &mut Vec<u8>) -> Vec<u64> {
        let mut tokens = Vec::new();
        while let Some((pos, _)) = self.marks.front()
            && *pos <= self.taken
            && !self.data.is_empty()
        {
            tokens.extend(self.marks.pop_front().map(|m| m.1).unwrap_or_default());
        }
        let mut n = max.min(self.data.len());
        if let Some((pos, _)) = self.marks.front() {
            n = n.min((pos - self.taken) as usize);
        }
        out.extend(self.data.drain(..n));
        self.taken += n as u64;
        tokens
    }

    pub fn pop(&mut self, max: usize, out: &mut Vec<u8>) {
        self.pop_message(max, out);
    }

    pub fn unpop(&mut self, bytes: &[u8]) {
        for &b in bytes.iter().rev() {
            self.data.push_front(b);
        }
        self.taken -= bytes.len() as u64;
    }

    pub fn unused(&self) -> bool {
        self.readers == 0 && self.writers == 0
    }

    pub fn read_events(&self, events: i32) -> i32 {
        let mut r = 0;
        if !self.data.is_empty() {
            r |= events & POLLIN;
        }
        if self.writers == 0 {
            r |= POLLHUP;
        }
        r
    }

    pub fn write_events(&self, events: i32) -> i32 {
        if self.readers == 0 {
            POLLERR
        } else if self.space() > 0 {
            events & POLLOUT
        } else {
            0
        }
    }
}
