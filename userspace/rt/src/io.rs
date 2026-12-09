use core::fmt;

use crate::sys::*;

pub const STDIN: usize = 0;
pub const STDOUT: usize = 1;
pub const STDERR: usize = 2;

pub const TCGETS: usize = 0x5401;
pub const TCSETS: usize = 0x5402;
pub const TIOCGWINSZ: usize = 0x5413;
pub const TIOCSPGRP: usize = 0x5410;

pub fn read(fd: usize, buf: &mut [u8]) -> isize {
    call3(SYS_READ, fd, buf.as_mut_ptr() as usize, buf.len())
}

pub fn write_all(fd: usize, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let n = call3(SYS_WRITE, fd, data.as_ptr() as usize, data.len());
        if n <= 0 {
            return false;
        }
        data = &data[n as usize..];
    }
    true
}

pub fn fcall(fd: usize, req: usize, buf: &mut [u8]) -> isize {
    call4(SYS_FCALL, fd, req, buf.as_mut_ptr() as usize, buf.len())
}

pub fn dup(fd: usize) -> isize {
    call3(SYS_DUP, fd, usize::MAX, 0)
}

pub fn dup2(fd: usize, to: usize) -> isize {
    call3(SYS_DUP, fd, to, 0)
}

pub fn close(fd: usize) -> isize {
    call1(SYS_CLOSE, fd)
}

#[derive(Clone, Copy)]
pub struct Termios(pub [u8; 36]);

impl Termios {
    pub fn get(fd: usize) -> Option<Termios> {
        let mut t = [0u8; 36];
        (fcall(fd, TCGETS, &mut t) >= 0).then_some(Termios(t))
    }

    pub fn set(&self, fd: usize) -> bool {
        let mut t = self.0;
        fcall(fd, TCSETS, &mut t) >= 0
    }

    pub fn lflag(&self) -> u32 {
        u32::from_le_bytes([self.0[12], self.0[13], self.0[14], self.0[15]])
    }

    pub fn set_lflag(&mut self, v: u32) {
        self.0[12..16].copy_from_slice(&v.to_le_bytes());
    }

    pub fn iflag(&self) -> u32 {
        u32::from_le_bytes([self.0[0], self.0[1], self.0[2], self.0[3]])
    }

    pub fn set_iflag(&mut self, v: u32) {
        self.0[0..4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn raw(mut self) -> Termios {
        self.set_lflag(self.lflag() & !(0x1 | 0x2 | 0x8 | 0x8000));
        self.set_iflag(self.iflag() & !0x100);
        self.0[17 + 6] = 1;
        self.0[17 + 5] = 0;
        self
    }
}

pub fn winsize(fd: usize) -> Option<(u16, u16)> {
    let mut w = [0u8; 8];
    (fcall(fd, TIOCGWINSZ, &mut w) >= 0).then(|| (u16::from_le_bytes([w[2], w[3]]), u16::from_le_bytes([w[0], w[1]])))
}

pub fn set_foreground(fd: usize, pid: usize) {
    let mut b = (pid as i32).to_le_bytes();
    fcall(fd, TIOCSPGRP, &mut b);
}

pub struct Out(pub usize);

impl fmt::Write for Out {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if write_all(self.0, s.as_bytes()) { Ok(()) } else { Err(fmt::Error) }
    }
}

#[macro_export]
macro_rules! out {
    ($($arg:tt)*) => {{
        let _ = core::fmt::Write::write_fmt(&mut $crate::io::Out($crate::io::STDOUT), format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! err {
    ($($arg:tt)*) => {{
        let _ = core::fmt::Write::write_fmt(&mut $crate::io::Out($crate::io::STDERR), format_args!($($arg)*));
    }};
}
