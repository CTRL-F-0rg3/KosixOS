#![no_std]
#![no_main]

extern crate alloc;

rt::entry!(main);

fn main() {
    let args = rt::env::args();
    let remove_home = args.iter().any(|a| a == "-r");
    let Some(name) = args.iter().skip(1).find(|a| !a.starts_with('-')) else {
        rt::err!("użycie: userdel [-r] nazwa\n  -r  usuń też katalog domowy\n");
        rt::sys::exit(2)
    };
    if !rt::cred::is_root() {
        rt::err!("userdel: wymaga uprawnień roota\n");
        rt::sys::exit(1)
    }
    match accounts::remove_user(name, remove_home) {
        Ok(()) => rt::out!("Usunięto użytkownika {name}\n"),
        Err(e) => {
            rt::err!("userdel: {}\n", e.message());
            rt::sys::exit(1)
        }
    }
}
