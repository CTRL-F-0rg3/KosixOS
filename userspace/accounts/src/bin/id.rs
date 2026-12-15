#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

rt::entry!(main);

fn main() {
    let c = match rt::env::args().get(1) {
        Some(name) => match accounts::user(name) {
            Some(u) => u.cred(),
            None => {
                rt::err!("id: nie ma użytkownika {name}\n");
                rt::sys::exit(1)
            }
        },
        None => rt::cred::current(),
    };
    let groups: Vec<String> = core::iter::once(c.gid).chain(c.groups().iter().copied().filter(|g| *g != c.gid)).map(|g| alloc::format!("{g}({})", accounts::group_name(g))).collect();
    rt::out!("uid={}({}) gid={}({}) grupy={}\n", c.uid, accounts::user_name(c.uid), c.gid, accounts::group_name(c.gid), groups.join(","));
}
