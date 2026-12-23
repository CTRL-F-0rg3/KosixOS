#![no_std]
#![no_main]

extern crate alloc;

use accounts::session::{Background, prompt, run, secret};

rt::entry!(main);

const ATTEMPTS: usize = 3;

fn main() {
    let host = rt::fs::read_to_string("sys:/hostname").map(|h| alloc::string::String::from(h.trim())).unwrap_or_default();
    for _ in 0..ATTEMPTS {
        let Some(name) = prompt(&alloc::format!("{host} login: ")) else { return };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let password = secret("Hasło: ").unwrap_or_default();
        let user = accounts::user(name);
        let accepted = match &user {
            Some(u) if rt::cred::is_root() => accounts::verify(&u.name, &password),
            Some(u) => accounts::auth::become_user(&u.name, &password).is_ok(),
            None => false,
        };
        let Some(user) = user.filter(|_| accepted) else {
            rt::time::sleep_ms(800);
            rt::out!("Niepoprawny login lub hasło\n\n");
            continue;
        };
        if rt::cred::is_root() && rt::cred::set(0, &user.cred()).is_err() {
            rt::err!("login: nie można przełączyć na {}\n", user.name);
            return;
        }
        rt::out!("\nWitaj, {}!\n", user.display_name());
        let env = user.env();
        let background = Background::start(&user, &env);
        let code = run(&[&user.shell], &env);
        background.stop();
        rt::sys::exit(code as usize);
    }
}
