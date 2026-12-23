//! User accounts: `/etc/passwd`, `/etc/group` and `/etc/shadow` with
//! PBKDF2-SHA256 password hashes.

#![no_std]

extern crate alloc;

pub mod sha256;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use rt::cred::Cred;
use rt::fs::{self, Error, Result};

pub const PASSWD: &str = "/etc/passwd";
pub const GROUP: &str = "/etc/group";
pub const SHADOW: &str = "/etc/shadow";
pub const SKEL: &str = "/etc/skel";
pub const ADMIN_GROUP: &str = "wheel";
pub const FIRST_UID: u32 = 1000;
pub const DEFAULT_SHELL: &str = "/bin/kosh";
const ROUNDS: u32 = 30_000;
const SCHEME: &str = "pbkdf2-sha256";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub full_name: String,
    pub home: String,
    pub shell: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub gid: u32,
    pub members: Vec<String>,
}

impl User {
    fn parse(line: &str) -> Option<User> {
        let f: Vec<&str> = line.split(':').collect();
        let [name, _, uid, gid, full_name, home, shell] = f[..] else { return None };
        Some(User {
            name: name.into(),
            uid: uid.parse().ok()?,
            gid: gid.parse().ok()?,
            full_name: full_name.into(),
            home: home.into(),
            shell: shell.into(),
        })
    }

    fn line(&self) -> String {
        format!("{}:x:{}:{}:{}:{}:{}", self.name, self.uid, self.gid, self.full_name, self.home, self.shell)
    }

    pub fn display_name(&self) -> &str {
        if self.full_name.is_empty() { &self.name } else { &self.full_name }
    }

    pub fn is_admin(&self) -> bool {
        self.uid == 0 || groups().iter().any(|g| g.name == ADMIN_GROUP && g.members.contains(&self.name))
    }

    pub fn cred(&self) -> Cred {
        let extra: Vec<u32> = groups().iter().filter(|g| g.gid != self.gid && g.members.contains(&self.name)).map(|g| g.gid).collect();
        Cred::new(self.uid, self.gid, &extra)
    }

    /// Environment for a login session of this user.
    pub fn env(&self) -> Vec<String> {
        alloc::vec![
            String::from("PATH=/bin:/usr/bin"),
            format!("HOME={}", self.home),
            format!("PWD={}", self.home),
            format!("USER={}", self.name),
            format!("LOGNAME={}", self.name),
            format!("SHELL={}", self.shell),
            rt::i18n::locale_env(rt::i18n::system_lang()),
            String::from("TERM=xterm-256color"),
        ]
    }
}

impl Group {
    fn parse(line: &str) -> Option<Group> {
        let f: Vec<&str> = line.split(':').collect();
        let [name, _, gid, members] = f[..] else { return None };
        Some(Group { name: name.into(), gid: gid.parse().ok()?, members: members.split(',').filter(|m| !m.is_empty()).map(String::from).collect() })
    }

    fn line(&self) -> String {
        format!("{}:x:{}:{}", self.name, self.gid, self.members.join(","))
    }
}

fn lines(path: &str) -> Vec<String> {
    fs::read_to_string(path)
        .map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect())
        .unwrap_or_default()
}

fn save(path: &str, lines: impl Iterator<Item = String>) -> Result<()> {
    let mut text = String::new();
    for l in lines {
        text.push_str(&l);
        text.push('\n');
    }
    let tmp = format!("{path}.new");
    if path == SHADOW {
        fs::write(&tmp, b"")?;
        fs::chmod(&tmp, 0o600)?;
    }
    fs::write(&tmp, text.as_bytes())?;
    fs::rename(&tmp, path)
}

pub fn users() -> Vec<User> {
    lines(PASSWD).iter().filter_map(|l| User::parse(l)).collect()
}

pub fn groups() -> Vec<Group> {
    lines(GROUP).iter().filter_map(|l| Group::parse(l)).collect()
}

pub fn user(name: &str) -> Option<User> {
    users().into_iter().find(|u| u.name == name)
}

pub fn user_by_uid(uid: u32) -> Option<User> {
    users().into_iter().find(|u| u.uid == uid)
}

pub fn group_by_gid(gid: u32) -> Option<Group> {
    groups().into_iter().find(|g| g.gid == gid)
}

pub fn group(name: &str) -> Option<Group> {
    groups().into_iter().find(|g| g.name == name)
}

pub fn user_name(uid: u32) -> String {
    user_by_uid(uid).map(|u| u.name).unwrap_or_else(|| uid.to_string())
}

pub fn group_name(gid: u32) -> String {
    group_by_gid(gid).map(|g| g.name).unwrap_or_else(|| gid.to_string())
}

/// Users that can log in: everyone with a home directory and a real shell.
pub fn login_users() -> Vec<User> {
    users().into_iter().filter(|u| u.home.starts_with('/') && u.home != "/" && !u.shell.ends_with("nologin")).collect()
}

pub fn current() -> Option<User> {
    user_by_uid(rt::cred::uid())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

fn random_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    if let Ok(mut f) = fs::File::open("sys:/random", fs::O_READ) {
        let _ = f.read(&mut salt);
    }
    let t = rt::time::now_ns().to_le_bytes();
    for (s, x) in salt.iter_mut().zip(t.iter().cycle()) {
        *s ^= x;
    }
    salt
}

pub fn hash_password(password: &str) -> String {
    let salt = random_salt();
    let key = sha256::pbkdf2(password.as_bytes(), &salt, ROUNDS);
    format!("${SCHEME}${ROUNDS}${}${}", hex(&salt), hex(&key))
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn check_hash(hash: &str, password: &str) -> bool {
    if hash.is_empty() {
        return password.is_empty();
    }
    let parts: Vec<&str> = hash.split('$').collect();
    let ["", scheme, rounds, salt, key] = parts[..] else { return false };
    let (Ok(rounds), Some(salt), Some(key)) = (rounds.parse::<u32>(), unhex(salt), unhex(key)) else { return false };
    scheme == SCHEME && rounds > 0 && constant_eq(&sha256::pbkdf2(password.as_bytes(), &salt, rounds), &key)
}

fn shadow() -> Vec<(String, String)> {
    lines(SHADOW).iter().filter_map(|l| l.split_once(':').map(|(n, h)| (n.into(), h.split(':').next().unwrap_or("").into()))).collect()
}

/// Only root can read /etc/shadow, so this works in privileged programs.
pub fn verify(name: &str, password: &str) -> bool {
    shadow().iter().any(|(n, h)| n == name && !h.starts_with('!') && check_hash(h, password))
}

pub fn is_locked(name: &str) -> bool {
    shadow().iter().any(|(n, h)| n == name && h.starts_with('!'))
}

pub fn set_password(name: &str, password: &str) -> Result<()> {
    let hash = hash_password(password);
    let mut entries = shadow();
    match entries.iter_mut().find(|(n, _)| n == name) {
        Some(e) => e.1 = hash,
        None => entries.push((name.into(), hash)),
    }
    save(SHADOW, entries.into_iter().map(|(n, h)| format!("{n}:{h}")))
}

pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z' | '_'))
        && name.len() <= 31
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'))
}

fn free_id(used: &[u32]) -> u32 {
    (FIRST_UID..).find(|id| !used.contains(id)).unwrap_or(FIRST_UID)
}

fn copy_tree(from: &str, to: &str, uid: u32, gid: u32) -> Result<()> {
    for e in fs::read_dir(from)? {
        let (src, dst) = (format!("{from}/{}", e.name), format!("{to}/{}", e.name));
        if e.is_dir {
            fs::mkdir(&dst)?;
            copy_tree(&src, &dst, uid, gid)?;
        } else {
            fs::copy(&src, &dst)?;
        }
        fs::chown(&dst, Some(uid), Some(gid))?;
    }
    Ok(())
}

pub struct NewUser<'a> {
    pub name: &'a str,
    pub full_name: &'a str,
    pub password: &'a str,
    pub admin: bool,
}

/// Creates the user, a personal group of the same name and a home directory
/// filled from /etc/skel that only the user can enter. Requires root.
pub fn add_user(new: &NewUser) -> Result<User> {
    if !valid_name(new.name) || new.full_name.contains(':') || new.full_name.contains('\n') {
        return Err(Error::Invalid);
    }
    let mut all = users();
    let mut all_groups = groups();
    if all.iter().any(|u| u.name == new.name) || all_groups.iter().any(|g| g.name == new.name) {
        return Err(Error::Exists);
    }
    let used: Vec<u32> = all.iter().map(|u| u.uid).chain(all_groups.iter().map(|g| g.gid)).collect();
    let id = free_id(&used);
    let user = User {
        name: new.name.into(),
        uid: id,
        gid: id,
        full_name: new.full_name.into(),
        home: format!("/home/{}", new.name),
        shell: DEFAULT_SHELL.into(),
    };
    all_groups.push(Group { name: new.name.into(), gid: id, members: Vec::new() });
    if new.admin {
        if let Some(g) = all_groups.iter_mut().find(|g| g.name == ADMIN_GROUP) {
            g.members.push(new.name.into());
        }
    }
    all.push(user.clone());
    save(GROUP, all_groups.iter().map(Group::line))?;
    save(PASSWD, all.iter().map(User::line))?;
    set_password(new.name, new.password)?;
    if !fs::exists(&user.home) {
        fs::mkdir(&user.home)?;
    }
    if fs::exists(SKEL) {
        copy_tree(SKEL, &user.home, user.uid, user.gid)?;
    }
    fs::chown(&user.home, Some(user.uid), Some(user.gid))?;
    fs::chmod(&user.home, 0o700)?;
    Ok(user)
}

fn remove_tree(path: &str) -> Result<()> {
    for e in fs::read_dir(path)? {
        let child = format!("{path}/{}", e.name);
        if e.is_dir {
            remove_tree(&child)?;
        } else {
            fs::remove(&child)?;
        }
    }
    fs::remove(path)
}

pub fn remove_user(name: &str, remove_home: bool) -> Result<()> {
    let target = user(name).ok_or(Error::NotFound)?;
    if target.uid == 0 {
        return Err(Error::Denied);
    }
    save(PASSWD, users().into_iter().filter(|u| u.name != name).map(|u| u.line()))?;
    let kept = groups().into_iter().filter(|g| !(g.name == name && g.gid == target.gid)).map(|mut g| {
        g.members.retain(|m| m != name);
        g
    });
    save(GROUP, kept.map(|g| g.line()))?;
    save(SHADOW, shadow().into_iter().filter(|(n, _)| n != name).map(|(n, h)| format!("{n}:{h}")))?;
    if remove_home && fs::exists(&target.home) {
        remove_tree(&target.home)?;
    }
    Ok(())
}

pub fn set_admin(name: &str, admin: bool) -> Result<()> {
    user(name).ok_or(Error::NotFound)?;
    let updated = groups().into_iter().map(|mut g| {
        if g.name == ADMIN_GROUP {
            g.members.retain(|m| m != name);
            if admin {
                g.members.push(name.into());
            }
        }
        g
    });
    save(GROUP, updated.map(|g| g.line()))
}

pub fn add_group(name: &str) -> Result<Group> {
    if !valid_name(name) {
        return Err(Error::Invalid);
    }
    let mut all = groups();
    if all.iter().any(|g| g.name == name) {
        return Err(Error::Exists);
    }
    let used: Vec<u32> = all.iter().map(|g| g.gid).chain(users().iter().map(|u| u.uid)).collect();
    let group = Group { name: name.into(), gid: free_id(&used), members: Vec::new() };
    all.push(group.clone());
    save(GROUP, all.iter().map(Group::line))?;
    Ok(group)
}

pub fn add_to_group(user_name: &str, group_name: &str) -> Result<()> {
    user(user_name).ok_or(Error::NotFound)?;
    let mut all = groups();
    let g = all.iter_mut().find(|g| g.name == group_name).ok_or(Error::NotFound)?;
    if !g.members.iter().any(|m| m == user_name) {
        g.members.push(user_name.into());
    }
    save(GROUP, all.iter().map(Group::line))
}

/// `rwxr-x---` style rendering of a mode, as `ls -l` prints it.
pub fn mode_string(dir: bool, mode: u32) -> String {
    let mut s = String::from(if dir { "d" } else { "-" });
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        let special = match shift {
            6 => mode & 0o4000 != 0,
            3 => mode & 0o2000 != 0,
            _ => mode & 0o1000 != 0,
        };
        s.push(match (bits & 1 != 0, special, shift) {
            (true, true, 0) => 't',
            (false, true, 0) => 'T',
            (true, true, _) => 's',
            (false, true, _) => 'S',
            (true, false, _) => 'x',
            (false, false, _) => '-',
        });
    }
    s
}

/// Client side of the privileged `auth:` service run by authd.
pub mod auth {
    use super::*;

    fn request(lines: &[&str]) -> Result<String> {
        let mut f = fs::File::open("auth:", fs::O_READ | fs::O_WRITE)?;
        f.write_all(lines.join("\n").as_bytes())?;
        let reply = f.read_to_end()?;
        Ok(String::from_utf8_lossy(&reply).into_owned())
    }

    /// Switches this process to `user`; root needs no password.
    pub fn become_user(user: &str, password: &str) -> Result<()> {
        request(&["become", user, password]).map(|_| ())
    }

    /// Switches this process to root after checking the caller's own password;
    /// only members of the `wheel` group may do this.
    pub fn sudo(password: &str) -> Result<()> {
        request(&["sudo", password]).map(|_| ())
    }

    pub fn change_password(user: &str, old: &str, new: &str) -> Result<()> {
        request(&["passwd", user, old, new]).map(|_| ())
    }

    /// Checks a password without changing anything (screen locks).
    pub fn check(user: &str, password: &str) -> bool {
        request(&["check", user, password]).is_ok()
    }

    // The calls below need an administrator: root, or a member of wheel
    // giving their own password as `admin_password`.

    pub fn add_user(admin_password: &str, new: &NewUser) -> Result<()> {
        let admin = if new.admin { "1" } else { "0" };
        request(&["useradd", admin_password, new.name, new.full_name, new.password, admin]).map(|_| ())
    }

    pub fn remove_user(admin_password: &str, name: &str) -> Result<()> {
        request(&["userdel", admin_password, name]).map(|_| ())
    }

    pub fn set_admin(admin_password: &str, name: &str, admin: bool) -> Result<()> {
        request(&["setadmin", admin_password, name, if admin { "1" } else { "0" }]).map(|_| ())
    }

    pub fn set_password(admin_password: &str, name: &str, password: &str) -> Result<()> {
        request(&["setpass", admin_password, name, password]).map(|_| ())
    }

    pub fn set_system_lang(admin_password: &str, lang: rt::i18n::Lang) -> Result<()> {
        request(&["lang", admin_password, lang.code()]).map(|_| ())
    }
}

/// Helpers shared by the command line tools: prompts and running programs.
pub mod session {
    use super::*;
    use rt::io::{self, STDIN, Termios};

    const ECHO: u32 = 0x8;
    const SESSION: &str = "session";

    pub fn prompt(text: &str) -> Option<String> {
        rt::out!("{text}");
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            if io::read(STDIN, &mut byte) <= 0 {
                return if line.is_empty() { None } else { Some(String::from_utf8_lossy(&line).into_owned()) };
            }
            match byte[0] {
                b'\n' | b'\r' => return Some(String::from_utf8_lossy(&line).into_owned()),
                b => line.push(b),
            }
        }
    }

    /// Like `prompt`, with the terminal echo turned off.
    pub fn secret(text: &str) -> Option<String> {
        let saved = Termios::get(STDIN);
        if let Some(mut t) = saved {
            t.set_lflag(t.lflag() & !ECHO);
            t.set(STDIN);
        }
        let line = prompt(text);
        if let Some(t) = saved {
            t.set(STDIN);
        }
        rt::out!("\n");
        line
    }

    pub fn find_program(name: &str) -> Option<String> {
        if name.contains('/') {
            return fs::stat(name).ok().filter(|s| !s.is_dir()).map(|_| name.into());
        }
        let path = rt::env::var("PATH").unwrap_or("/bin:/usr/bin");
        path.split(':').filter(|d| !d.is_empty()).map(|d| format!("{d}/{name}")).find(|p| fs::stat(p).is_ok_and(|s| !s.is_dir()))
    }

    pub fn executable(path: &str) -> bool {
        fs::stat(path).is_ok_and(|s| rt::cred::current().allows(s.uid(), s.gid(), s.mode, 1))
    }

    /// Runs a program in the foreground with the given environment and
    /// returns its exit code.
    pub fn run(args: &[&str], env: &[String]) -> i32 {
        let Some(path) = find_program(args[0]) else {
            rt::err!("{}: nie znaleziono polecenia\n", args[0]);
            return 127;
        };
        if !executable(&path) {
            rt::err!("{path}: brak uprawnień do uruchomienia\n");
            return 126;
        }
        let image = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                rt::err!("{path}: {}\n", e.message());
                return 126;
            }
        };
        let mut argv: Vec<&str> = args.to_vec();
        argv[0] = &path;
        if let Some(loader) = rt::proc::interpreter(&image) {
            let mut parts = alloc::vec![loader];
            parts.extend_from_slice(&argv);
            let Ok(image) = fs::read(loader) else {
                rt::err!("{loader}: brak programu ładującego\n");
                return 126;
            };
            return spawn_wait(&image, &parts, env);
        }
        spawn_wait(&image, &argv, env)
    }

    fn spawn_wait(image: &[u8], args: &[&str], env: &[String]) -> i32 {
        let env: Vec<&str> = env.iter().map(String::as_str).collect();
        let pid = match rt::proc::spawn(image, args, &env, None) {
            Ok(pid) => pid,
            Err(e) => {
                rt::err!("{}: {}\n", args[0], e.message());
                return 126;
            }
        };
        io::set_foreground(STDIN, pid);
        let code = match rt::proc::wait(Some(pid), false) {
            Ok(Some(exit)) => exit.code,
            _ => 1,
        };
        io::set_foreground(STDIN, 0);
        code
    }

    /// Programs of the session file (`/etc/sys/session`, or the user's own
    /// `~/.config/kosix/session`), one command per line, running in the background.
    pub struct Background {
        pids: Vec<usize>,
    }

    impl Background {
        pub fn start(user: &User, env: &[String]) -> Self {
            let own = format!("{}/.config/kosix/{SESSION}", user.home);
            let system = rt::config::system_path(SESSION);
            let text = fs::read_to_string(&own).or_else(|_| fs::read_to_string(&system)).unwrap_or_default();
            let commands = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
            Background { pids: commands.filter_map(|c| start_command(c, env)).collect() }
        }

        /// Ends the programs together with everything they started.
        pub fn stop(self) {
            let processes = rt::dev::processes();
            let mut tree = self.pids;
            let mut next = 0;
            while next < tree.len() {
                let parent = tree[next] as u64;
                tree.extend(processes.iter().filter(|p| p.parent == parent).map(|p| p.pid as usize));
                next += 1;
            }
            for pid in tree {
                let _ = rt::proc::kill(pid, 0);
            }
        }
    }

    fn start_command(command: &str, env: &[String]) -> Option<usize> {
        let args: Vec<&str> = command.split_whitespace().collect();
        let env: Vec<&str> = env.iter().map(String::as_str).collect();
        let started = fs::read(args[0]).and_then(|image| rt::proc::spawn(&image, &args, &env, None));
        if let Err(e) = &started {
            rt::err!("{}: {}\n", args[0], e.message());
        }
        started.ok()
    }

    /// The current environment with the identity variables of `user`.
    pub fn env_for(user: &User, login: bool) -> Vec<String> {
        if login {
            return user.env();
        }
        let ids = ["HOME", "USER", "LOGNAME", "SHELL"];
        let mut env: Vec<String> = rt::env::block().into_iter().filter(|e| !ids.iter().any(|k| e.starts_with(&format!("{k}=")))).collect();
        env.extend(user.env().into_iter().filter(|e| ids.iter().any(|k| e.starts_with(&format!("{k}=")))));
        env
    }
}
