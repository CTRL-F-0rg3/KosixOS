#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::vec::Vec;

use accounts::session::{env_for, run, secret};

rt::entry!(main);

fn usage() -> ! {
    rt::err!("użycie: su [-] [użytkownik] [-c polecenie]\n");
    rt::sys::exit(2)
}

fn main() {
    let args = rt::env::args();
    let mut login = false;
    let mut name = "root";
    let mut command = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-" | "-l" | "--login" => login = true,
            "-c" => {
                command = Some(args.get(i + 1).unwrap_or_else(|| usage()).as_str());
                i += 1;
            }
            a if a.starts_with('-') => usage(),
            a => name = a,
        }
        i += 1;
    }
    let Some(target) = accounts::user(name) else {
        rt::err!("su: nie ma użytkownika {name}\n");
        rt::sys::exit(1)
    };
    let password = if rt::cred::is_root() { Default::default() } else { secret("Hasło: ").unwrap_or_default() };
    if let Err(e) = accounts::auth::become_user(&target.name, &password) {
        rt::err!("su: {}\n", if e == rt::fs::Error::Denied { "niepoprawne hasło" } else { e.message() });
        rt::sys::exit(1)
    }
    let env = env_for(&target, login);
    let code = match command {
        Some(cmd) => {
            let argv: Vec<&str> = alloc::vec![target.shell.as_str(), "-c", cmd];
            run(&argv, &env)
        }
        None => {
            if login {
                rt::out!("{}\n", format!("Zalogowano jako {}", target.name));
            }
            run(&[&target.shell], &env)
        }
    };
    rt::sys::exit(code as usize)
}
