//! The runtime under every KosixOS program: system calls, files and schemes,
//! processes, IPC endpoints, time, configuration, credentials and i18n.
//!
//! Programs without std start with [`entry!`] and print with [`println!`];
//! drivers reach hardware through [`hw`] and [`dev`], services implement
//! [`scheme::Scheme`]. std programs enable the `hosted` feature.

#![no_std]

extern crate alloc;

pub mod config;
pub mod cred;
pub mod dev;
pub mod env;
pub mod fs;
pub mod gpu;
pub mod heap;
pub mod hw;
pub mod i18n;
pub mod io;
pub mod ipc;
pub mod proc;
pub mod scheme;
pub mod sys;
pub mod time;

use core::fmt::{self, Write};

#[cfg(not(feature = "hosted"))]
#[global_allocator]
static HEAP: heap::Heap = heap::Heap::new();

pub struct DebugOut;

impl Write for DebugOut {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for chunk in s.as_bytes().chunks(4096) {
            sys::debug_write(chunk);
        }
        Ok(())
    }
}

/// Collects a message on the stack and hands it to the kernel in one
/// write, so lines from processes on other CPUs don't interleave with it.
pub struct LineBuf {
    buf: [u8; 512],
    len: usize,
}

impl LineBuf {
    pub const fn new() -> Self {
        LineBuf { buf: [0; 512], len: 0 }
    }

    pub fn flush(&mut self) {
        if self.len > 0 {
            sys::debug_write(&self.buf[..self.len]);
            self.len = 0;
        }
    }
}

impl Default for LineBuf {
    fn default() -> Self {
        Self::new()
    }
}

impl Write for LineBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut bytes = s.as_bytes();
        while !bytes.is_empty() {
            if self.len == self.buf.len() {
                self.flush();
            }
            let n = bytes.len().min(self.buf.len() - self.len);
            self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
            self.len += n;
            bytes = &bytes[n..];
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        let mut b = $crate::LineBuf::new();
        let _ = core::fmt::Write::write_fmt(&mut b, format_args!($($arg)*));
        b.flush();
    }};
}

#[macro_export]
macro_rules! println {
    () => { $crate::print!("\n") };
    ($($arg:tt)*) => {{
        let mut b = $crate::LineBuf::new();
        let _ = core::fmt::Write::write_fmt(&mut b, format_args!($($arg)*));
        let _ = core::fmt::Write::write_str(&mut b, "\n");
        b.flush();
    }};
}

#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        pub extern "C" fn _start_userspace() -> ! {
            core::arch::naked_asm!("mov rdi, rsp", "and rsp, -16", "call {start}", "ud2", start = sym __rt_start)
        }

        extern "C" fn __rt_start(sp: *const u64) -> ! {
            unsafe { $crate::env::init(sp) };
            $main();
            $crate::sys::exit(0)
        }
    };
}

#[cfg(not(feature = "hosted"))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("[panic] pid {}: {}", sys::pid(), info);
    sys::exit(101)
}
