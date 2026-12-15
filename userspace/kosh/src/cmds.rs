use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;

use rt::dev;
use rt::fs::{self, Error, File, O_CREATE, O_READ, O_WRITE};
use rt::io::{self, Out};
use rt::time::DateTime;

use crate::perm::{self, Names};
use crate::{Io, Shell, file_name, split_scheme};

pub const NAMES: &[&str] = &[
    "accent", "arp", "cat", "cd", "chmod", "chown", "chrt", "clear", "cp", "date", "df", "dmesg", "echo", "env", "exit", "export", "false", "free", "grep", "head", "help",
    "history", "hostname", "ifconfig", "ip", "kill", "lock", "logout", "ls", "lua", "man", "mkdir", "mv", "neofetch", "notify", "open", "ping", "poweroff", "ps",
    "pwd", "reboot", "renice", "rm", "rmdir", "sched", "schemes", "shutdown", "sleep", "source", "stat", "sync", "tail", "theme", "tiling",
    "touch", "true", "type", "uname", "unset", "uptime", "wc", "which", "whoami",
];

const HELP: &str = "\x1b[1mPliki\x1b[0m      ls [-la] cd pwd cat head tail wc grep touch mkdir [-p] rm [-rf] rmdir mv cp [-r] stat
\x1b[1mSystem\x1b[0m     dmesg ps kill free df uptime uname [-a] date hostname whoami schemes sync sleep
\x1b[1mUżytkownicy\x1b[0m chmod [-R] <tryb> chown [-R] <użytkownik[:grupa]> id su sudo passwd logout
            useradd [-a] [-c nazwa] <login>  userdel [-r]  usermod -a|-A|-G  groupadd
\x1b[1mSieć\x1b[0m       ip/ifconfig [eth0] ping <adres IPv4> arp
\x1b[1mHarmonogram\x1b[0m sched [pid]  renice <nice> <pid>  chrt -f|-r <1-99> <pid>  chrt -o|-b|-i <nice> <pid>
\x1b[1mZasilanie\x1b[0m  poweroff shutdown reboot
\x1b[1mPowłoka\x1b[0m    echo export unset env history which type source exit clear lua true false
\x1b[1mPodręcznik\x1b[0m man [temat]   (man kosix: od czego zacząć)
\x1b[1mPulpit\x1b[0m     open <aplikacja|plik> theme accent tiling lock notify   (gdy działa loom)

Składnia: a ; b   a && b   a || b   a | b   > plik  >> plik  < plik  2> plik  2>&1  $ZMIENNA  ~  \"…\"  '…'
Programy są szukane w $PATH (domyślnie /bin:/usr/bin). Ścieżki mogą mieć schemat, np. sys:/proc, boot:/.";

struct Ctx<'a> {
    io: &'a Io,
}

impl Ctx<'_> {
    fn out(&self) -> Out {
        Out(self.io.out)
    }

    fn print(&self, s: &str) {
        io::write_all(self.io.out, s.as_bytes());
    }

    fn fail(&self, cmd: &str, what: &str, e: Error) -> i32 {
        let _ = writeln!(Out(self.io.err), "{cmd}: {what}: {}", e.message());
        1
    }

    fn usage(&self, text: &str) -> i32 {
        let _ = writeln!(Out(self.io.err), "użycie: {text}");
        2
    }

    fn read_input(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = io::read(self.io.inp, &mut buf);
            if n <= 0 {
                return out;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
    }
}

fn split_flags<'a>(args: &[&'a str]) -> (String, Vec<&'a str>) {
    let mut flags = String::new();
    let mut rest = Vec::new();
    let mut done = false;
    for &a in args {
        if !done && a == "--" {
            done = true;
        } else if !done && a.len() > 1 && a.starts_with('-') && !a[1..].starts_with(|c: char| c.is_ascii_digit()) {
            flags.push_str(&a[1..]);
        } else {
            rest.push(a);
        }
    }
    (flags, rest)
}

pub fn human(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{n} B") } else { format!("{v:.1} {}", UNITS[u]) }
}

fn tz() -> i32 {
    rt::env::var("TZ_OFFSET").and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn loom(cmd: &str) -> Result<(), Error> {
    let mut f = File::open("loom:/ctl", O_WRITE)?;
    f.write_all(cmd.as_bytes())?;
    f.write_all(b"\n")
}

fn remove(path: &str, recursive: bool) -> Result<(), Error> {
    if recursive && fs::stat(path)?.is_dir() {
        for e in fs::read_dir(path)? {
            remove(&format!("{}/{}", path.trim_end_matches('/'), e.name), true)?;
        }
    }
    fs::remove(path)
}

fn copy(from: &str, to: &str, recursive: bool) -> Result<u64, Error> {
    if !fs::stat(from)?.is_dir() {
        return fs::copy(from, to);
    }
    if !recursive {
        return Err(Error::IsDir);
    }
    match fs::mkdir(to) {
        Ok(()) | Err(Error::Exists) => {}
        Err(e) => return Err(e),
    }
    let mut total = 0;
    for e in fs::read_dir(from)? {
        total += copy(&format!("{}/{}", from.trim_end_matches('/'), e.name), &format!("{}/{}", to.trim_end_matches('/'), e.name), true)?;
    }
    Ok(total)
}

fn target(sh: &Shell, src: &str, dst: &str) -> String {
    let dst = sh.path(dst);
    if fs::stat(&dst).is_ok_and(|s| s.is_dir()) { format!("{}/{}", dst.trim_end_matches('/'), file_name(src)) } else { dst }
}

fn mkdir_p(path: &str) -> Result<(), Error> {
    let (prefix, rest) = match split_scheme(path) {
        Some((s, r)) => (format!("{s}:"), r),
        None => (String::new(), path),
    };
    let mut cur = prefix;
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        cur.push('/');
        cur.push_str(part);
        match fs::mkdir(&cur) {
            Ok(()) | Err(Error::Exists) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn inputs(sh: &Shell, c: &Ctx, cmd: &str, files: &[&str]) -> Result<Vec<(String, Vec<u8>)>, i32> {
    if files.is_empty() {
        return Ok(alloc::vec![(String::from("-"), c.read_input())]);
    }
    let mut out = Vec::new();
    for f in files {
        match fs::read(&sh.path(f)) {
            Ok(b) => out.push((f.to_string(), b)),
            Err(e) => return Err(c.fail(cmd, f, e)),
        }
    }
    Ok(out)
}

const MAN_DIR: &str = "/usr/share/man";

/// Topic names are file names without Polish letters: `man dźwięk` finds dzwiek.txt.
fn man_topic(name: &str) -> String {
    name.chars()
        .map(|ch| match ch.to_lowercase().next().unwrap_or(ch) {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            other => other,
        })
        .collect()
}

fn man(c: &Ctx, topic: Option<&str>) -> i32 {
    let Some(topic) = topic else {
        let mut topics: Vec<String> = fs::read_dir(MAN_DIR)
            .map(|entries| entries.into_iter().filter_map(|e| e.name.strip_suffix(".txt").map(String::from)).collect())
            .unwrap_or_default();
        topics.sort();
        let _ = writeln!(c.out(), "Tematy podręcznika: {}\nUżycie: man <temat>", topics.join(" "));
        return 0;
    };
    let path = format!("{MAN_DIR}/{}.txt", man_topic(topic));
    match fs::read_to_string(&path) {
        Ok(text) => {
            c.print(&text);
            0
        }
        Err(_) => {
            let _ = writeln!(Out(c.io.err), "man: brak strony „{topic}”; lista tematów: man");
            1
        }
    }
}

fn cat(sh: &Shell, c: &Ctx, files: &[&str]) -> i32 {
    if files.is_empty() {
        io::write_all(c.io.out, &c.read_input());
        return 0;
    }
    let mut buf = alloc::vec![0u8; 16 * 1024];
    for f in files {
        let mut file = match File::open(&sh.path(f), O_READ) {
            Ok(file) => file,
            Err(e) => return c.fail("cat", f, e),
        };
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) if io::write_all(c.io.out, &buf[..n]) => {}
                Ok(_) => return 1,
                Err(e) => return c.fail("cat", f, e),
            }
        }
    }
    0
}

fn ls(sh: &Shell, c: &Ctx, args: &[&str]) -> i32 {
    let (flags, rest) = split_flags(args);
    let long = flags.contains('l');
    let all = flags.contains('a');
    let targets: Vec<&str> = if rest.is_empty() { alloc::vec![sh.cwd.as_str()] } else { rest };
    let mut code = 0;
    let many = targets.len() > 1;
    let names = if long { Some(Names::load()) } else { None };
    for t in &targets {
        let path = sh.path(t);
        let st = match fs::stat(&path) {
            Ok(s) => s,
            Err(e) => {
                code = c.fail("ls", t, e);
                continue;
            }
        };
        if !st.is_dir() {
            let _ = writeln!(c.out(), "{t}");
            continue;
        }
        if many {
            let _ = writeln!(c.out(), "{t}:");
        }
        let mut entries = match fs::read_dir(&path) {
            Ok(e) => e,
            Err(e) => {
                code = c.fail("ls", t, e);
                continue;
            }
        };
        entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
        let base = path.trim_end_matches('/');
        let mut line = String::new();
        for e in entries.iter().filter(|e| all || !e.name.starts_with('.')) {
            if long {
                let st = fs::stat(&format!("{base}/{}", e.name)).unwrap_or_default();
                let d = DateTime::from_unix(st.mtime as i64 + tz() as i64 * 60);
                let mut mode = accounts::mode_string(e.is_dir, st.mode);
                if st.kind == fs::KIND_CHAR {
                    mode.replace_range(0..1, "c");
                }
                let name = if e.is_dir { format!("\x1b[1;34m{}/\x1b[0m", e.name) } else { e.name.clone() };
                let names = names.as_ref().unwrap();
                let _ = writeln!(
                    c.out(),
                    "{mode} {:<8} {:<8} {:>10}  {:04}-{:02}-{:02} {:02}:{:02}  {name}",
                    names.user(st.uid()),
                    names.group(st.gid()),
                    if e.is_dir { String::from("-") } else { human(st.size) },
                    d.year,
                    d.month,
                    d.day,
                    d.hour,
                    d.minute
                );
            } else {
                if e.is_dir {
                    line.push_str(&format!("\x1b[1;34m{}/\x1b[0m  ", e.name));
                } else {
                    line.push_str(&e.name);
                    line.push_str("  ");
                }
            }
        }
        if !long && !line.is_empty() {
            let _ = writeln!(c.out(), "{}", line.trim_end());
        }
    }
    code
}

fn neofetch(c: &Ctx) {
    let i = dev::sysinfo();
    let s = i.uptime_ns / 1_000_000_000;
    let user = accounts::user_name(rt::cred::uid());
    let host = fs::read_to_string("sys:/hostname").map(|h| h.trim().to_string()).unwrap_or_default();
    let (cols, rows) = io::winsize(c.io.out).unwrap_or((0, 0));
    let logo = ["   ▄█▀▀▀█▄   ", "  ▐█ ◕ ◕ █▌  ", "  ▐█  ‿  █▌  ", "   ▀█▄▄▄█▀   ", "  ▄▀▀ ▀ ▀▀▄  "];
    let info = [
        format!("\x1b[1;36m{user}@{host}\x1b[0m"),
        format!("\x1b[1mSystem\x1b[0m   KosixOS {} x86_64", dev::sysinfo().version()),
        String::from("\x1b[1mJądro\x1b[0m    mikrojądro kosix (C, Zig, asm)"),
        String::from("\x1b[1mPowłoka\x1b[0m  kosh"),
        format!("\x1b[1mTerminal\x1b[0m {}x{}", cols, rows),
        format!("\x1b[1mPamięć\x1b[0m   {} / {}", human(i.mem_total - i.mem_free), human(i.mem_total)),
        format!("\x1b[1mCzas\x1b[0m     {} min {} s", s / 60, s % 60),
        format!("\x1b[1mSchematy\x1b[0m {}", fs::schemes().join(", ")),
    ];
    for (n, text) in info.iter().enumerate() {
        let l = logo.get(n).copied().unwrap_or("             ");
        let _ = writeln!(c.out(), "\x1b[35m{l}\x1b[0m {text}");
    }
}

pub fn builtin(sh: &mut Shell, args: &[&str], io: &Io) -> Option<i32> {
    let c = Ctx { io };
    let cmd = args[0];
    let rest = &args[1..];
    if cmd == "lua" && sh.find_program(cmd).is_some() {
        return None;
    }
    let code = match cmd {
        "help" => {
            let _ = writeln!(c.out(), "{HELP}");
            0
        }
        "man" => man(&c, rest.first().copied()),
        "true" | ":" => 0,
        "false" => 1,
        "exit" => {
            sh.running = false;
            rest.first().and_then(|v| v.parse().ok()).unwrap_or(sh.status)
        }
        "dmesg" => {
            // log of the kernel and every driver since boot; `dmesg | tail -n 30` for the end
            let log = rt::sys::klog();
            c.print(&String::from_utf8_lossy(&log));
            0
        }
        "clear" => {
            c.print("\x1b[H\x1b[2J\x1b[3J");
            0
        }
        "pwd" => {
            let _ = writeln!(c.out(), "{}", sh.cwd);
            0
        }
        "cd" => {
            let home = rt::env::var("HOME").unwrap_or("/");
            let arg = rest.first().copied().unwrap_or(home);
            let arg = if arg == "-" { rt::env::var("OLDPWD").unwrap_or(home) } else { arg };
            let dir = sh.path(arg);
            match fs::stat(&dir) {
                Ok(st) if st.is_dir() => {
                    let old = sh.cwd.clone();
                    rt::env::set_var("OLDPWD", &old);
                    sh.set_cwd(dir);
                    0
                }
                Ok(_) => c.fail("cd", arg, Error::NotDir),
                Err(e) => c.fail("cd", arg, e),
            }
        }
        "echo" => {
            let (newline, words) = match rest.first() {
                Some(&"-n") => (false, &rest[1..]),
                _ => (true, rest),
            };
            let mut s = words.join(" ");
            if newline {
                s.push('\n');
            }
            c.print(&s);
            0
        }
        "export" if rest.is_empty() => {
            for (k, v) in rt::env::vars() {
                let _ = writeln!(c.out(), "export {k}=\"{v}\"");
            }
            0
        }
        "export" => {
            for a in rest {
                if let Some((k, v)) = a.split_once('=') {
                    rt::env::set_var(k, v);
                }
            }
            0
        }
        "unset" => {
            for a in rest {
                rt::env::remove_var(a);
            }
            0
        }
        "env" => {
            for (k, v) in rt::env::vars() {
                let _ = writeln!(c.out(), "{k}={v}");
            }
            0
        }
        "history" => {
            for (i, h) in sh.editor.history.iter().enumerate() {
                let _ = writeln!(c.out(), "{:>5}  {h}", i + 1);
            }
            0
        }
        "which" | "type" => {
            let mut code = 0;
            for a in rest {
                if NAMES.contains(a) {
                    let _ = writeln!(c.out(), "{a}: polecenie wbudowane kosh");
                } else if let Some(p) = sh.find_program(a) {
                    let _ = writeln!(c.out(), "{p}");
                } else {
                    let _ = writeln!(Out(io.err), "{a}: nie znaleziono");
                    code = 1;
                }
            }
            code
        }
        "source" | "." => match rest.first() {
            Some(f) => {
                let p = sh.path(f);
                sh.source(&p, io)
            }
            None => c.usage("source <plik>"),
        },
        "sleep" => match rest.first().and_then(|v| v.parse::<f64>().ok()) {
            Some(s) => {
                rt::time::sleep_ms((s * 1000.0) as u64);
                0
            }
            None => c.usage("sleep <sekundy>"),
        },
        "ls" | "dir" => ls(sh, &c, rest),
        "cat" => cat(sh, &c, rest),
        "head" | "tail" => {
            let mut n = 10usize;
            let mut files = Vec::new();
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                if *a == "-n" {
                    n = it.next().and_then(|v| v.parse().ok()).unwrap_or(10);
                } else if let Some(v) = a.strip_prefix('-').and_then(|v| v.parse().ok()) {
                    n = v;
                } else {
                    files.push(*a);
                }
            }
            match inputs(sh, &c, cmd, &files) {
                Ok(list) => {
                    for (_, data) in list {
                        let text = String::from_utf8_lossy(&data);
                        let lines: Vec<&str> = text.lines().collect();
                        let pick = if cmd == "head" { &lines[..n.min(lines.len())] } else { &lines[lines.len().saturating_sub(n)..] };
                        for l in pick {
                            let _ = writeln!(c.out(), "{l}");
                        }
                    }
                    0
                }
                Err(code) => code,
            }
        }
        "wc" => match inputs(sh, &c, "wc", rest) {
            Ok(list) => {
                for (name, data) in list {
                    let text = String::from_utf8_lossy(&data);
                    let _ = writeln!(c.out(), "{:>7} {:>7} {:>8} {}", text.lines().count(), text.split_whitespace().count(), data.len(), if name == "-" { "" } else { &name });
                }
                0
            }
            Err(code) => code,
        },
        "grep" => {
            let (flags, rest) = split_flags(rest);
            let Some((pattern, files)) = rest.split_first() else { return Some(c.usage("grep [-inv] <wzorzec> [plik…]")) };
            let icase = flags.contains('i');
            let number = flags.contains('n');
            let invert = flags.contains('v');
            let pat = if icase { pattern.to_lowercase() } else { pattern.to_string() };
            match inputs(sh, &c, "grep", files) {
                Ok(list) => {
                    let mut found = false;
                    let many = list.len() > 1;
                    for (name, data) in list {
                        for (i, l) in String::from_utf8_lossy(&data).lines().enumerate() {
                            let hay = if icase { l.to_lowercase() } else { l.to_string() };
                            if hay.contains(&pat) != invert {
                                found = true;
                                let prefix = if many { format!("\x1b[35m{name}\x1b[0m:") } else { String::new() };
                                let num = if number { format!("\x1b[32m{}\x1b[0m:", i + 1) } else { String::new() };
                                let _ = writeln!(c.out(), "{prefix}{num}{l}");
                            }
                        }
                    }
                    if found { 0 } else { 1 }
                }
                Err(code) => code,
            }
        }
        "touch" if rest.is_empty() => c.usage("touch <plik…>"),
        "touch" => {
            let mut code = 0;
            for a in rest {
                if let Err(e) = File::open(&sh.path(a), O_WRITE | O_CREATE) {
                    code = c.fail("touch", a, e);
                }
            }
            code
        }
        "mkdir" => {
            let (flags, rest) = split_flags(rest);
            if rest.is_empty() {
                return Some(c.usage("mkdir [-p] <katalog…>"));
            }
            let mut code = 0;
            for a in rest {
                let p = sh.path(a);
                let r = if flags.contains('p') { mkdir_p(&p) } else { fs::mkdir(&p) };
                if let Err(e) = r {
                    code = c.fail("mkdir", a, e);
                }
            }
            code
        }
        "rm" | "rmdir" => {
            let (flags, rest) = split_flags(rest);
            if rest.is_empty() {
                return Some(c.usage("rm [-rf] <ścieżka…>"));
            }
            let recursive = flags.contains('r') || flags.contains('R');
            let force = flags.contains('f');
            let mut code = 0;
            for a in rest {
                let p = sh.path(a);
                if p == "/" || p == "/home" || p.ends_with(":/") {
                    let _ = writeln!(Out(io.err), "{cmd}: {a}: odmowa usunięcia");
                    code = 1;
                    continue;
                }
                match remove(&p, recursive) {
                    Err(Error::NotFound) if force => {}
                    Err(e) => code = c.fail(cmd, a, e),
                    Ok(()) => {}
                }
            }
            code
        }
        "mv" | "cp" => {
            let (flags, rest) = split_flags(rest);
            if rest.len() != 2 {
                return Some(c.usage(&format!("{cmd} [-r] <źródło> <cel>")));
            }
            let from = sh.path(rest[0]);
            let to = target(sh, &from, rest[1]);
            let r = if cmd == "mv" {
                match fs::rename(&from, &to) {
                    Err(Error::Invalid) if fs::split_scheme(&from).0 != fs::split_scheme(&to).0 => copy(&from, &to, true).and_then(|_| remove(&from, true)),
                    r => r,
                }
            } else {
                copy(&from, &to, flags.contains('r') || flags.contains('R')).map(|_| ())
            };
            match r {
                Ok(()) => 0,
                Err(e) => c.fail(cmd, rest[0], e),
            }
        }
        "stat" if rest.is_empty() => c.usage("stat <ścieżka…>"),
        "stat" => {
            let mut code = 0;
            for a in rest {
                let p = sh.path(a);
                match fs::stat(&p) {
                    Ok(st) => {
                        let d = DateTime::from_unix(st.mtime as i64 + tz() as i64 * 60);
                        let kind = match st.kind {
                            fs::KIND_DIR => "katalog",
                            fs::KIND_CHAR => "urządzenie znakowe",
                            _ => "plik",
                        };
                        let _ = writeln!(
                            c.out(),
                            "  ścieżka:     {p}\n  typ:         {kind}\n  rozmiar:     {} ({} B)\n  i-węzeł:     {}\n  uprawnienia: {} ({:04o})\n  właściciel:  {} ({})\n  grupa:       {} ({})\n  zmieniono:   {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                            human(st.size),
                            st.size,
                            st.ino,
                            accounts::mode_string(st.is_dir(), st.mode),
                            st.mode,
                            accounts::user_name(st.uid()),
                            st.uid(),
                            accounts::group_name(st.gid()),
                            st.gid(),
                            d.year,
                            d.month,
                            d.day,
                            d.hour,
                            d.minute,
                            d.second
                        );
                    }
                    Err(e) => code = c.fail("stat", a, e),
                }
            }
            code
        }
        "ps" => {
            c.print(&perm::ps_table());
            0
        }
        "chmod" | "chown" => {
            let (flags, rest) = split_flags(rest);
            let recursive = flags.contains('R');
            let [spec, paths @ ..] = &rest[..] else {
                return Some(c.usage(if cmd == "chmod" { "chmod [-R] <tryb|u+x,go-w> <ścieżka…>" } else { "chown [-R] <użytkownik[:grupa]|:grupa> <ścieżka…>" }));
            };
            if paths.is_empty() {
                return Some(c.usage(&format!("{cmd} [-R] … <ścieżka…>")));
            }
            let owner = if cmd == "chown" {
                match perm::resolve_owner(spec) {
                    Ok(o) => Some(o),
                    Err(_) => return Some(c.fail(cmd, spec, Error::NotFound)),
                }
            } else {
                None
            };
            let mut code = 0;
            for a in paths {
                let result = perm::walk(&sh.path(a), recursive, &mut |p| match owner {
                    Some((uid, gid)) => fs::chown(p, uid, gid),
                    None => {
                        let st = fs::stat(p)?;
                        let mode = perm::parse_mode(spec, st.mode, st.is_dir()).ok_or(Error::Invalid)?;
                        fs::chmod(p, mode)
                    }
                });
                if let Err(e) = result {
                    code = c.fail(cmd, a, e);
                }
            }
            code
        }
        "logout" => {
            if rt::env::var("XDG_SESSION_TYPE").is_some() {
                perm::end_session();
            }
            sh.running = false;
            0
        }
        "kill" => {
            let (flags, rest) = split_flags(rest);
            let sig: i32 = flags.parse().unwrap_or(15);
            if rest.is_empty() {
                return Some(c.usage("kill [-SYGNAŁ] <pid…>"));
            }
            let mut code = 0;
            for a in rest {
                match a.parse::<usize>() {
                    Ok(pid) => {
                        if let Err(e) = rt::proc::kill(pid, 128 + sig) {
                            code = c.fail("kill", a, e);
                        }
                    }
                    Err(_) => code = c.usage("kill <pid>"),
                }
            }
            code
        }
        "ip" | "ifconfig" => {
            let path = match rest.iter().find(|a| a.starts_with("eth")) {
                Some(i) => format!("net:/{i}"),
                None => String::from("net:/interfaces"),
            };
            match fs::read_to_string(&path) {
                Ok(t) => {
                    c.print(&t);
                    0
                }
                Err(e) => c.fail(cmd, &path, e),
            }
        }
        "arp" => match fs::read_to_string("net:/arp") {
            Ok(t) => {
                c.print(&t);
                0
            }
            Err(e) => c.fail("arp", "net:/arp", e),
        },
        "ping" => match rest.first() {
            Some(host) => match fs::read_to_string(&format!("net:/ping/{host}")) {
                Ok(t) => {
                    c.print(&t);
                    if t.contains(" 0 odebrano") { 1 } else { 0 }
                }
                Err(e) => c.fail("ping", host, e),
            },
            None => c.usage("ping <adres IPv4>"),
        },
        "sched" => {
            let pid = rest.first().and_then(|p| p.parse::<usize>().ok()).unwrap_or(0);
            match rt::proc::sched_get(pid) {
                Some(p) => {
                    let label = if p.policy == rt::proc::SCHED_FIFO || p.policy == rt::proc::SCHED_RR { "priorytet RT" } else { "nice" };
                    let _ = writeln!(
                        c.out(),
                        "polityka: {}\n{label}: {}\nczas CPU: {} ms\nvruntime: {} ms\nprzełączenia: {}\nczekanie w kolejce: {} ms",
                        p.policy_name(),
                        p.priority,
                        p.runtime_ns / 1_000_000,
                        p.vruntime_ns / 1_000_000,
                        p.switches,
                        p.wait_ns / 1_000_000
                    );
                    0
                }
                None => c.fail("sched", rest.first().copied().unwrap_or("0"), Error::NotFound),
            }
        }
        "renice" => match (rest.first().and_then(|v| v.parse::<i32>().ok()), rest.get(1).and_then(|v| v.parse::<usize>().ok())) {
            (Some(n), Some(pid)) => match rt::proc::nice(pid, n) {
                Ok(()) => 0,
                Err(e) => c.fail("renice", rest[1], e),
            },
            _ => c.usage("renice <nice -20..19> <pid>"),
        },
        "chrt" => {
            let policy = match rest.first().copied() {
                Some("-f") => rt::proc::SCHED_FIFO,
                Some("-r") => rt::proc::SCHED_RR,
                Some("-b") => rt::proc::SCHED_BATCH,
                Some("-i") => rt::proc::SCHED_IDLE,
                Some("-o") => rt::proc::SCHED_NORMAL,
                _ => return Some(c.usage("chrt -f|-r <1-99> <pid> | chrt -o|-b|-i <nice> <pid>")),
            };
            match (rest.get(1).and_then(|v| v.parse::<i32>().ok()), rest.get(2).and_then(|v| v.parse::<usize>().ok())) {
                (Some(prio), Some(pid)) => match rt::proc::sched_set(pid, policy, prio) {
                    Ok(()) => 0,
                    Err(e) => c.fail("chrt", rest[2], e),
                },
                _ => c.usage("chrt -f|-r <1-99> <pid> | chrt -o|-b|-i <nice> <pid>"),
            }
        }
        "free" => {
            let i = dev::sysinfo();
            let _ = writeln!(c.out(), "{:<8}{:>12}{:>12}{:>12}", "", "razem", "użyte", "wolne");
            let _ = writeln!(c.out(), "{:<8}{:>12}{:>12}{:>12}", "Pamięć:", human(i.mem_total), human(i.mem_total - i.mem_free), human(i.mem_free));
            0
        }
        "df" => match fs::read_to_string("file:?") {
            Ok(t) => {
                let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('='))).unwrap_or("0");
                let total: u64 = get("rozmiar").parse().unwrap_or(0);
                let free: u64 = get("wolne").parse().unwrap_or(0);
                let pct = ((total - free) * 100).checked_div(total).unwrap_or(0);
                let _ = writeln!(c.out(), "SCHEMAT  SYSTEM    ROZMIAR    UŻYTE      WOLNE      UŻYCIE");
                let _ = writeln!(c.out(), "file:    {:<9} {:<10} {:<10} {:<10} {pct}%", get("system"), human(total), human(total - free), human(free));
                0
            }
            Err(e) => c.fail("df", "file:", e),
        },
        "uptime" => {
            let s = dev::sysinfo().uptime_ns / 1_000_000_000;
            let _ = writeln!(c.out(), "działa od {}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
            0
        }
        "uname" => {
            let info = dev::sysinfo();
            if rest.contains(&"-a") {
                let _ = writeln!(c.out(), "KosixOS kosix {} x86_64 mikrojądro, procesory: {}", info.version(), info.cpus);
            } else {
                let _ = writeln!(c.out(), "KosixOS");
            }
            0
        }
        "date" => {
            let d = DateTime::now(tz());
            let _ = writeln!(c.out(), "{:04}-{:02}-{:02} {:02}:{:02}:{:02}", d.year, d.month, d.day, d.hour, d.minute, d.second);
            0
        }
        "whoami" => {
            let _ = writeln!(c.out(), "{}", accounts::user_name(rt::cred::uid()));
            0
        }
        "hostname" if rest.is_empty() => match fs::read_to_string("sys:/hostname") {
            Ok(h) => {
                c.print(&h);
                0
            }
            Err(e) => c.fail("hostname", "sys:/hostname", e),
        },
        "hostname" => match File::open("sys:/hostname", O_WRITE).and_then(|mut f| f.write_all(format!("{}\n", rest[0]).as_bytes())) {
            Ok(()) => 0,
            Err(e) => c.fail("hostname", rest[0], e),
        },
        "schemes" => {
            for s in fs::schemes() {
                let _ = writeln!(c.out(), "{s}:");
            }
            0
        }
        "sync" => match File::open("file:/", fs::O_STAT).and_then(|f| f.sync()) {
            Ok(()) => 0,
            Err(e) => c.fail("sync", "file:", e),
        },
        "poweroff" | "shutdown" | "halt" | "reboot" => {
            let op = if cmd == "reboot" { "reboot" } else { "poweroff" };
            if loom(&format!("power {op}")).is_ok() {
                return Some(0);
            }
            match File::open("sys:/power", O_WRITE).and_then(|mut f| f.write_all(op.as_bytes())) {
                Ok(()) => 0,
                Err(e) => c.fail(cmd, "sys:/power", e),
            }
        }
        "neofetch" | "fetch" => {
            neofetch(&c);
            0
        }
        "lua" => {
            let lua = sh.lua.get_or_insert_with(luaconf::Lua::new);
            let r = lua.eval(&rest.join(" "));
            for line in core::mem::take(&mut lua.output) {
                let _ = writeln!(c.out(), "{line}");
            }
            match r {
                Ok(vals) if !vals.is_empty() => {
                    let s: Vec<String> = vals.iter().map(|v| format!("{v:?}")).collect();
                    let _ = writeln!(c.out(), "{}", s.join("\t"));
                    0
                }
                Ok(_) => 0,
                Err(e) => {
                    let _ = writeln!(Out(io.err), "lua: {e}");
                    1
                }
            }
        }
        "open" | "theme" | "accent" | "tiling" | "lock" | "notify" => {
            let mut line = String::from(cmd);
            for a in rest {
                let full = sh.path(a);
                line.push(' ');
                line.push_str(if cmd == "open" && fs::stat(&full).is_ok() { &full } else { a });
            }
            match loom(&line) {
                Ok(()) => 0,
                Err(_) => {
                    let _ = writeln!(Out(io.err), "{cmd}: środowisko graficzne nie jest dostępne");
                    1
                }
            }
        }
        _ => return None,
    };
    Some(code)
}
