#![no_std]
#![no_main]

extern crate alloc;

rt::entry!(main);

fn main() {
    let Some(name) = rt::env::args().get(1) else {
        rt::err!("użycie: groupadd nazwa\n");
        rt::sys::exit(2)
    };
    if !rt::cred::is_root() {
        rt::err!("groupadd: wymaga uprawnień roota\n");
        rt::sys::exit(1)
    }
    match accounts::add_group(name) {
        Ok(g) => rt::out!("Utworzono grupę {} (gid {})\n", g.name, g.gid),
        Err(e) => {
            rt::err!("groupadd: {}\n", e.message());
            rt::sys::exit(1)
        }
    }
}
