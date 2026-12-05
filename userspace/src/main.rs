#![no_std]
#![no_main]

<<<<<<< Updated upstream
=======
#[no_mangle]
pub extern "C" fn _start() -> ! {
    lo #![no_std]
#![no_main]

>>>>>>> Stashed changes
extern crate alloc;

mod heap;
mod sys;

use alloc::string::String;
use alloc::vec::Vec;

#[global_allocator]
static HEAP: heap::Bump = heap::Bump::new();

pub extern "C" fn _start() -> ! {
    let mut v: Vec<u32> = Vec::new();
    for i in 0..8 {
        v.push(i);
    }
    let mut s = String::from("hello from rust userspace, sum=");
    s.push((b'0' + v.iter().sum::<u32>() as u8 % 10) as char);
    s.push('\n');
    sys::debug_write(s.as_bytes());
    sys::exit(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    sys::exit(101)
}
