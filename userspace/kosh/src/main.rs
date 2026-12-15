#![no_std]
#![no_main]

extern crate alloc;

mod cmds;
mod line;
mod parse;
mod perm;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use rt::fs::{self, File, O_APPEND, O_CREATE, O_READ, O_TRUNC, O_WRITE};
use rt::io::{self, STDERR, STDIN, STDOUT};

use crate::line::{Editor, Read};
use crate::parse::{Join, RedirKind, Vars};

rt::entry!(main);

pub const DEFAULT_PATH: &str = "/bin:/usr/bin";

#[derive(Clone, Copy)]
pub struct Io {
    pub inp: usize,
    pub out: usize,
    pub err: usize,
}

pub struct Shell {
    pub cwd: String,
    pub status: i32,
    pub editor: Editor,
    pub running: bool,
    pub lua: Option<luaconf::Lua>,
    pipe_seq: usize,
    background: bool,
    jobs: Vec<usize>,
}

struct ShellVars<'a>(&'a Shell);

impl Vars for ShellVars<'_> {
    fn get(&self, name: &str) -> Option<String> {
        match name {
            "?" => Some(self.0.status.to_string()),
            "$" => Some(rt::sys::pid().to_string()),
            "PWD" => Some(self.0.cwd.clone()),
            n => rt::env::var(n).map(String::from),
        }
    }
}

pub fn normalize(path: &str) -> String {
    let (scheme, rest) = match split_scheme(path) {
        Some((s, r)) => (Some(s), r),
        None => (None, path),
    };
    let mut parts: Vec<&str> = Vec::new();
    for p in rest.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let mut out = String::new();
    if let Some(s) = scheme {
        out.push_str(s);
        out.push(':');
    }
    out.push('/');
    out.push_str(&parts.join("/"));
    out
}

fn complete(cwd: &str, word: &str, command: bool) -> Vec<String> {
    let mut out = Vec::new();
    if command && !word.contains('/') {
        for b in cmds::NAMES {
            if b.starts_with(word) {
                out.push(String::from(*b));
            }
        }
        for dir in rt::env::var("PATH").unwrap_or(DEFAULT_PATH).split(':') {
            if let Ok(entries) = fs::read_dir(dir) {
                out.extend(entries.into_iter().filter(|e| !e.is_dir && e.name.starts_with(word)).map(|e| e.name));
            }
        }
        return out;
    }
    let (dir_part, prefix) = match word.rfind('/') {
        Some(i) => (&word[..=i], &word[i + 1..]),
        None => ("", word),
    };
    let dir = if dir_part.is_empty() { String::from(cwd) } else { resolve(cwd, dir_part) };
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries {
            if e.name.starts_with(prefix) {
                out.push(format!("{dir_part}{}{}", e.name, if e.is_dir { "/" } else { "" }));
            }
        }
    }
    out
}

pub fn resolve(cwd: &str, arg: &str) -> String {
    if split_scheme(arg).is_some() || arg.starts_with('/') {
        normalize(arg)
    } else {
        normalize(&format!("{cwd}/{arg}"))
    }
}

pub fn split_scheme(path: &str) -> Option<(&str, &str)> {
    let (s, r) = path.split_once(':')?;
    (!s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))).then_some((s, r))
}

pub fn file_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or(path)
}

impl Shell {
    fn new() -> Self {
        let me = accounts::current();
        let home = me.as_ref().map(|u| u.home.clone()).unwrap_or_else(|| String::from("/"));
        let cwd = rt::env::var("PWD").filter(|p| !p.is_empty()).unwrap_or(&home);
        let mut sh = Shell { cwd: normalize(cwd), status: 0, editor: Editor::new(), running: true, lua: None, pipe_seq: 0, background: false, jobs: Vec::new() };
        if fs::stat(&sh.cwd).map(|s| !s.is_dir()).unwrap_or(true) {
            sh.cwd = String::from("/");
        }
        rt::env::set_var("PWD", &sh.cwd);
        let user = me.as_ref().map(|u| u.name.clone()).unwrap_or_else(|| accounts::user_name(rt::cred::uid()));
        for (k, v) in [("PATH", DEFAULT_PATH), ("HOME", home.as_str()), ("TERM", "xterm-256color"), ("USER", user.as_str()), ("SHELL", "/bin/kosh")] {
            if rt::env::var(k).is_none() {
                rt::env::set_var(k, v);
            }
        }
        rt::env::set_var("PWD", &sh.cwd.clone());
        sh
    }

    pub fn path(&self, arg: &str) -> String {
        resolve(&self.cwd, arg)
    }

    pub fn set_cwd(&mut self, dir: String) {
        rt::env::set_var("PWD", &dir);
        self.cwd = dir;
    }

    fn prompt(&self) -> String {
        let home = rt::env::var("HOME").unwrap_or("/");
        let dir = if home != "/" && self.cwd == home {
            String::from("~")
        } else if let Some(rest) = self.cwd.strip_prefix(home).filter(|r| r.starts_with('/')) {
            format!("~{rest}")
        } else {
            self.cwd.clone()
        };
        let user = rt::env::var("USER").map(String::from).unwrap_or_else(|| accounts::user_name(rt::cred::uid()));
        let host = fs::read_to_string("sys:/hostname").map(|h| h.trim().to_string()).unwrap_or_else(|_| String::from("kosix"));
        let sign = if rt::cred::is_root() { "#" } else { "$" };
        let mark = if self.status == 0 { format!("\x1b[1;32m{sign}") } else { format!("\x1b[1;31m{sign}") };
        format!("\x1b[1;36m{user}@{host}\x1b[0m:\x1b[1;34m{dir}\x1b[0m{mark}\x1b[0m ")
    }

    pub fn find_program(&self, name: &str) -> Option<String> {
        if name.contains('/') || split_scheme(name).is_some() {
            let p = self.path(name);
            return fs::stat(&p).ok().filter(|s| !s.is_dir()).map(|_| p);
        }
        let path = rt::env::var("PATH").unwrap_or(DEFAULT_PATH);
        path.split(':').filter(|d| !d.is_empty()).map(|d| normalize(&format!("{d}/{name}"))).find(|p| fs::stat(p).is_ok_and(|s| !s.is_dir()))
    }

    fn temp_path(&mut self) -> String {
        let _ = fs::mkdir("/tmp");
        self.pipe_seq += 1;
        format!("/tmp/.kosh-{}-{}", rt::sys::pid(), self.pipe_seq)
    }

    pub fn run_line(&mut self, src: &str) {
        let pipelines = match parse::parse(src, &ShellVars(self)) {
            Ok(p) => p,
            Err(e) => {
                rt::err!("kosh: {e}\n");
                self.status = 2;
                return;
            }
        };
        for p in pipelines {
            let skip = match p.join {
                Join::Always => false,
                Join::And => self.status != 0,
                Join::Or => self.status == 0,
            };
            if skip {
                continue;
            }
            let count = p.stages.len();
            let mut input: Option<String> = None;
            for (i, stage) in p.stages.into_iter().enumerate() {
                let output = (i + 1 < count).then(|| self.temp_path());
                self.background = p.background && output.is_none();
                self.status = self.run_command(stage, input.as_deref(), output.as_deref());
                self.background = false;
                if let Some(prev) = input.take() {
                    let _ = fs::remove(&prev);
                }
                input = output;
            }
            if let Some(last) = input {
                let _ = fs::remove(&last);
            }
            if !self.running {
                return;
            }
        }
    }

    fn run_command(&mut self, cmd: parse::Command, pipe_in: Option<&str>, pipe_out: Option<&str>) -> i32 {
        let mut io = Io { inp: STDIN, out: STDOUT, err: STDERR };
        let mut files: Vec<File> = Vec::new();
        let mut open = |path: &str, flags: usize| -> Result<usize, i32> {
            match File::open(path, flags) {
                Ok(f) => {
                    let fd = f.fd();
                    files.push(f);
                    Ok(fd)
                }
                Err(e) => {
                    rt::err!("kosh: {}: {}\n", path, e.message());
                    Err(1)
                }
            }
        };
        if let Some(p) = pipe_in {
            match open(p, O_READ) {
                Ok(fd) => io.inp = fd,
                Err(c) => return c,
            }
        }
        if let Some(p) = pipe_out {
            match open(p, O_WRITE | O_CREATE | O_TRUNC) {
                Ok(fd) => io.out = fd,
                Err(c) => return c,
            }
        }
        for r in &cmd.redirs {
            let target = self.path(&r.target);
            let res = match r.kind {
                RedirKind::In => open(&target, O_READ).map(|fd| io.inp = fd),
                RedirKind::Out => open(&target, O_WRITE | O_CREATE | O_TRUNC).map(|fd| io.out = fd),
                RedirKind::Append => open(&target, O_WRITE | O_CREATE | O_APPEND).map(|fd| io.out = fd),
                RedirKind::Err => open(&target, O_WRITE | O_CREATE | O_TRUNC).map(|fd| io.err = fd),
                RedirKind::ErrAppend => open(&target, O_WRITE | O_CREATE | O_APPEND).map(|fd| io.err = fd),
                RedirKind::ErrToOut => {
                    io.err = io.out;
                    Ok(())
                }
            };
            if let Err(c) = res {
                return c;
            }
        }
        if cmd.args.is_empty() {
            for (k, v) in &cmd.assigns {
                rt::env::set_var(k, v);
            }
            return 0;
        }
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        if let Some(code) = cmds::builtin(self, &args, &io) {
            return code;
        }
        self.spawn(&args, &cmd.assigns, &io)
    }

    pub fn spawn(&mut self, args: &[&str], assigns: &[(String, String)], io: &Io) -> i32 {
        let Some(path) = self.find_program(args[0]) else {
            rt::err!("kosh: {}: nie znaleziono polecenia\n", args[0]);
            return 127;
        };
        let image = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                rt::err!("kosh: {}: {}\n", path, e.message());
                return 126;
            }
        };
        if image.starts_with(b"#!") {
            let line = image.split(|&b| b == b'\n').next().unwrap_or(&[]);
            let interp = String::from_utf8_lossy(&line[2..]).trim().to_string();
            let mut parts: Vec<&str> = interp.split_whitespace().collect();
            if parts.first().is_some_and(|p| matches!(file_name(p), "sh" | "kosh")) {
                return self.source(&path, io);
            }
            parts.push(&path);
            parts.extend_from_slice(&args[1..]);
            return self.spawn(&parts, assigns, io);
        }
        if !image.starts_with(b"\x7fELF") {
            return self.source(&path, io);
        }
        if let Some(loader) = rt::proc::interpreter(&image) {
            let mut parts = alloc::vec![loader, path.as_str()];
            parts.extend_from_slice(&args[1..]);
            return self.spawn(&parts, assigns, io);
        }
        let mut env = rt::env::block();
        env.retain(|e| !assigns.iter().any(|(k, _)| e.starts_with(&format!("{k}="))));
        env.extend(assigns.iter().map(|(k, v)| format!("{k}={v}")));
        let env: Vec<&str> = env.iter().map(String::as_str).collect();
        let pid = match rt::proc::spawn(&image, args, &env, Some([io.inp as i32, io.out as i32, io.err as i32])) {
            Ok(pid) => pid,
            Err(e) => {
                rt::err!("kosh: {}: {}\n", args[0], e.message());
                return 126;
            }
        };
        drop(image);
        if self.background {
            self.jobs.push(pid);
            rt::out!("[{}] {}\n", self.jobs.len(), pid);
            return 0;
        }
        io::set_foreground(STDIN, pid);
        let code = match rt::proc::wait(Some(pid), false) {
            Ok(Some(exit)) => exit.code,
            _ => 1,
        };
        io::set_foreground(STDIN, 0);
        if code > 128 && code < 160 {
            let sig = code - 128;
            match sig {
                2 => rt::err!("\n"),
                9 | 15 => rt::err!("Zabity\n"),
                _ => rt::err!("Zakończony sygnałem {sig}\n"),
            }
        }
        code
    }

    fn reap_jobs(&mut self) {
        self.jobs.retain(|&pid| match rt::proc::wait(Some(pid), true) {
            Ok(None) => true,
            Ok(Some(exit)) => {
                rt::out!("[{}] zakończony (kod {})\n", pid, exit.code);
                false
            }
            Err(_) => false,
        });
    }

    pub fn source(&mut self, path: &str, io: &Io) -> i32 {
        match fs::read_to_string(path) {
            Ok(text) => {
                let mut code = 0;
                for line in text.lines() {
                    if line.starts_with("#!") {
                        continue;
                    }
                    self.run_line(line);
                    code = self.status;
                    if !self.running {
                        break;
                    }
                }
                code
            }
            Err(e) => {
                let _ = core::fmt::Write::write_fmt(&mut io::Out(io.err), format_args!("kosh: {}: {}\n", path, e.message()));
                1
            }
        }
    }

    fn interactive(&mut self) {
        rt::out!("\x1b[1mKosixOS\x1b[0m — kosh. Wpisz \x1b[1mhelp\x1b[0m, aby zobaczyć polecenia.\n");
        let rc = format!("{}/.koshrc", rt::env::var("HOME").unwrap_or("/"));
        if fs::stat(&rc).is_ok() {
            self.source(&rc, &Io { inp: STDIN, out: STDOUT, err: STDERR });
        }
        while self.running {
            self.reap_jobs();
            let prompt = self.prompt();
            let cwd = self.cwd.clone();
            match self.editor.read(&prompt, &|w: &str, c: bool| complete(&cwd, w, c)) {
                Read::Line(l) => self.run_line(&l),
                Read::Interrupt => self.status = 130,
                Read::Eof => break,
            }
        }
    }
}

fn main() {
    let mut sh = Shell::new();
    let args: Vec<String> = rt::env::args().to_vec();
    let code = match args.get(1).map(String::as_str) {
        Some("-c") => {
            sh.run_line(args.get(2).map(String::as_str).unwrap_or(""));
            sh.status
        }
        Some(script) => {
            let path = sh.path(script);
            sh.source(&path, &Io { inp: STDIN, out: STDOUT, err: STDERR })
        }
        None => {
            sh.interactive();
            sh.status
        }
    };
    rt::sys::exit(code as usize)
}
