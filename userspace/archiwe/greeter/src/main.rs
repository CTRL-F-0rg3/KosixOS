#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use accounts::User;
use rt::println;

rt::entry!(main);

const SCREEN: &str = "/usr/bin/login-screen";
const SESSION: &str = "/usr/bin/kterm";
const CONFIG: &str = "/etc/sys/greeter.conf";
const LIVE_USER: &str = "kosix";
/// login-screen exits with this plus the uid of the user who logged in.
const LOGGED_IN: i32 = 1000;
const RETRY_MS: u64 = 2000;
const FS_WAIT_MS: u64 = 50;

fn wait_for_root_fs() {
    while !rt::fs::exists(accounts::PASSWD) {
        rt::time::sleep_ms(FS_WAIT_MS);
    }
}

/// The live system (fsd serves the installer there) logs its demo account in.
fn live_user() -> Option<User> {
    rt::fs::schemes().iter().any(|s| s == "install").then(|| accounts::user(LIVE_USER)).flatten()
}

fn autologin() -> Option<User> {
    if let Some(user) = live_user() {
        return Some(user);
    }
    let text = rt::fs::read_to_string(CONFIG).ok()?;
    let name = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "autologin")?.1.trim();
    if name.is_empty() { None } else { accounts::user(name) }
}

fn run(path: &str, env: &[String]) -> Option<i32> {
    let image = rt::fs::read(path).ok()?;
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    let pid = rt::proc::spawn(&image, &[path], &env, None).ok()?;
    drop(image);
    rt::proc::wait(Some(pid), false).ok().flatten().map(|e| e.code)
}

/// Ends whatever the user left running so the next session starts clean
/// and the compositor's shell slot is free again.
fn end_session(uid: u32) {
    for p in rt::dev::processes() {
        if p.uid == uid && p.pid as usize != rt::sys::pid() {
            let _ = rt::proc::kill(p.pid as usize, 0);
        }
    }
}

fn session(user: &User) {
    println!("[greeter] sesja użytkownika {} (uid {})", user.name, user.uid);
    if rt::cred::set_for_next_spawn(&user.cred()).is_err() {
        println!("[greeter] nie można ustawić tożsamości {}", user.name);
        return;
    }
    let mut env = user.env();
    env.push(String::from("XDG_SESSION_TYPE=kosix"));
    match run(SESSION, &env) {
        Some(code) => println!("[greeter] koniec sesji {} (kod {code})", user.name),
        None => println!("[greeter] nie można uruchomić {SESSION}"),
    }
    end_session(user.uid);
}

fn main() {
    wait_for_root_fs();
    if let Some(user) = autologin() {
        session(&user);
    }
    let lang = rt::i18n::locale_env(rt::i18n::system_lang());
    let env = alloc::vec![String::from("PATH=/bin:/usr/bin"), String::from("HOME=/root"), lang];
    loop {
        match run(SCREEN, &env) {
            Some(code) if code >= LOGGED_IN => match accounts::user_by_uid((code - LOGGED_IN) as u32) {
                Some(user) => session(&user),
                None => println!("[greeter] nieznany uid {}", code - LOGGED_IN),
            },
            Some(_) => {}
            None => {
                println!("[greeter] nie można uruchomić {SCREEN}");
                rt::time::sleep_ms(RETRY_MS);
            }
        }
    }
}
