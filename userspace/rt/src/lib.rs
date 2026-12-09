#![no_std]

extern crate alloc;

pub mod dev;
pub mod env;
pub mod fs;
pub mod gpu;
pub mod heap;
pub mod hw;
pub mod io;
pub mod ipc;
pub mod proc;
pub mod scheme;
pub mod sys;
pub mod time;

use core::fmt::{self, Write};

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

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        let _ = core::fmt::Write::write_fmt(&mut $crate::DebugOut, format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! println {
    () => { $crate::print!("\n") };
    ($($arg:tt)*) => {{
        $crate::print!($($arg)*);
        $crate::print!("\n");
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

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("[panic] pid {}: {}", sys::pid(), info);
    sys::exit(101)
}
