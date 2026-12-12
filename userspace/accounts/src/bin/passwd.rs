#![no_std]
#![no_main]

extern crate alloc;

use accounts::session::secret;

rt::entry!(main);

fn main() {
    let args = rt::env::args();
    let me = accounts::current();
    let name = match (args.get(1), &me) {
        (Some(n), _) => n.clone(),
        (None, Some(u)) => u.name.clone(),
        (None, None) => {
            rt::err!("passwd: nie wiadomo, kim jesteś\n");
            rt::sys::exit(1)
        }
    };
    if accounts::user(&name).is_none() {
        rt::err!("passwd: nie ma użytkownika {name}\n");
        rt::sys::exit(1)
    }
    rt::out!("Zmiana hasła użytkownika {name}\n");
    let old = if rt::cred::is_root() { Default::default() } else { secret("Obecne hasło: ").unwrap_or_default() };
    let new = secret("Nowe hasło: ").unwrap_or_default();
    if new.is_empty() {
        rt::err!("passwd: hasło nie może być puste\n");
        rt::sys::exit(1)
    }
    if secret("Powtórz nowe hasło: ").unwrap_or_default() != new {
        rt::err!("passwd: hasła się różnią\n");
        rt::sys::exit(1)
    }
    match accounts::auth::change_password(&name, &old, &new) {
        Ok(()) => rt::out!("Hasło zmienione.\n"),
        Err(e) => {
            rt::err!("passwd: {}\n", if e == rt::fs::Error::Denied { "brak uprawnień lub złe hasło" } else { e.message() });
            rt::sys::exit(1)
        }
    }
}
