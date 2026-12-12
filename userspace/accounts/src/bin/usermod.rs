#![no_std]
#![no_main]

extern crate alloc;

rt::entry!(main);

fn usage() -> ! {
    rt::err!("użycie: usermod -a nazwa        nadaj prawa administratora\n       usermod -A nazwa        odbierz prawa administratora\n       usermod -G grupa nazwa  dopisz do grupy\n");
    rt::sys::exit(2)
}

fn main() {
    let args: alloc::vec::Vec<&str> = rt::env::args().iter().map(|s| s.as_str()).collect();
    if !rt::cred::is_root() {
        rt::err!("usermod: wymaga uprawnień roota\n");
        rt::sys::exit(1)
    }
    let result = match args[1..] {
        ["-a", name] => accounts::set_admin(name, true),
        ["-A", name] => accounts::set_admin(name, false),
        ["-G", group, name] => accounts::add_to_group(name, group),
        _ => usage(),
    };
    if let Err(e) = result {
        rt::err!("usermod: {}\n", e.message());
        rt::sys::exit(1)
    }
}
