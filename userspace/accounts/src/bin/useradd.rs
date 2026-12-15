#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;

use accounts::NewUser;
use accounts::session::secret;

rt::entry!(main);

fn usage() -> ! {
    rt::err!("użycie: useradd [-a] [-c \"Imię Nazwisko\"] nazwa\n  -a  administrator (grupa wheel, może używać sudo)\n");
    rt::sys::exit(2)
}

fn main() {
    let args = rt::env::args();
    let (mut admin, mut full_name, mut name) = (false, String::new(), None);
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-a" | "--admin" => admin = true,
            "-c" => {
                full_name = args.get(i + 1).cloned().unwrap_or_else(|| usage());
                i += 1;
            }
            a if a.starts_with('-') => usage(),
            a => name = Some(String::from(a)),
        }
        i += 1;
    }
    let Some(name) = name else { usage() };
    if !rt::cred::is_root() {
        rt::err!("useradd: wymaga uprawnień roota (spróbuj: sudo useradd …)\n");
        rt::sys::exit(1)
    }
    if !accounts::valid_name(&name) {
        rt::err!("useradd: niepoprawna nazwa — małe litery, cyfry, '_' i '-', zaczyna się literą\n");
        rt::sys::exit(1)
    }
    let password = secret(&alloc::format!("Hasło dla {name}: ")).unwrap_or_default();
    if password.is_empty() || secret("Powtórz hasło: ").unwrap_or_default() != password {
        rt::err!("useradd: hasła puste lub różne\n");
        rt::sys::exit(1)
    }
    match accounts::add_user(&NewUser { name: &name, full_name: &full_name, password: &password, admin }) {
        Ok(u) => rt::out!("Utworzono użytkownika {} (uid {}), katalog domowy {}\n", u.name, u.uid, u.home),
        Err(e) => {
            rt::err!("useradd: {}\n", e.message());
            rt::sys::exit(1)
        }
    }
}
