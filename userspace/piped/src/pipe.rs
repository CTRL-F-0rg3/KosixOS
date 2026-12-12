use alloc::collections::VecDeque;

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
        n
    }

    pub fn pop(&mut self, max: usize, out: &mut alloc::vec::Vec<u8>) {
        let n = max.min(self.data.len());
        out.extend(self.data.drain(..n));
    }

    pub fn unpop(&mut self, bytes: &[u8]) {
        for &b in bytes.iter().rev() {
            self.data.push_front(b);
        }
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
