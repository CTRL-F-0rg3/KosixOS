#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

rt::entry!(main);

fn main() {
    let mut v: Vec<u32> = Vec::new();
    for i in 0..8 {
        v.push(i);
    }
    let mut s = String::from("hello from rust userspace, sum=");
    s.push((b'0' + v.iter().sum::<u32>() as u8 % 10) as char);
    rt::println!("{}", s);
}
