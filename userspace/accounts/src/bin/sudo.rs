#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use accounts::session::{env_for, find_program, run, secret};

rt::entry!(main);

fn main() {
    let args = rt::env::args();
    let shell = matches!(args.get(1).map(String::as_str), Some("-i" | "-s"));
    if args.len() < 2 {
        rt::err!("użycie: sudo polecenie [argumenty…]\n       sudo -i   (powłoka roota)\n");
        rt::sys::exit(2)
    }
    if !rt::cred::is_root() {
        let me = accounts::current().map(|u| u.name).unwrap_or_default();
        let mut granted = false;
        for _ in 0..3 {
            let password = secret(&alloc::format!("[sudo] hasło użytkownika {me}: ")).unwrap_or_default();
            match accounts::auth::sudo(&password) {
                Ok(()) => {
                    granted = true;
                    break;
                }
                Err(_) if accounts::current().is_some_and(|u| !u.is_admin()) => {
                    rt::err!("sudo: {me} nie należy do grupy {} — tę operację może wykonać tylko administrator\n", accounts::ADMIN_GROUP);
                    rt::sys::exit(1)
                }
                Err(_) => rt::err!("Niepoprawne hasło, spróbuj ponownie.\n"),
            }
        }
        if !granted {
            rt::sys::exit(1)
        }
    }
    let root = accounts::user_by_uid(0);
    let env = root.as_ref().map(|r| env_for(r, false)).unwrap_or_else(rt::env::block);
    let sh = root.map(|r| r.shell).unwrap_or_else(|| String::from(accounts::DEFAULT_SHELL));
    let code = if shell {
        run(&[&sh], &env)
    } else if find_program(&args[1]).is_some() {
        let argv: Vec<&str> = args[1..].iter().map(String::as_str).collect();
        run(&argv, &env)
    } else {
        let line = args[1..].join(" ");
        run(&[&sh, "-c", &line], &env)
    };
    rt::sys::exit(code as usize)
}
