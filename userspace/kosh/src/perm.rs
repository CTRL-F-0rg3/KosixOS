use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use accounts::{Group, User};
use rt::fs::{self, Error, Result};

/// User and group names, read once per command instead of once per file.
pub struct Names {
    users: Vec<User>,
    groups: Vec<Group>,
}

impl Names {
    pub fn load() -> Names {
        Names { users: accounts::users(), groups: accounts::groups() }
    }

    pub fn user(&self, uid: u32) -> String {
        self.users.iter().find(|u| u.uid == uid).map(|u| u.name.clone()).unwrap_or_else(|| format!("{uid}"))
    }

    pub fn group(&self, gid: u32) -> String {
        self.groups.iter().find(|g| g.gid == gid).map(|g| g.name.clone()).unwrap_or_else(|| format!("{gid}"))
    }
}

fn who_bits(who: &str) -> u32 {
    if who.is_empty() || who.contains('a') {
        return 0o7777;
    }
    let mut mask = 0;
    for c in who.chars() {
        mask |= match c {
            'u' => 0o4700,
            'g' => 0o2070,
            'o' => 0o1007,
            _ => 0,
        };
    }
    mask
}

fn perm_bits(perms: &str, dir: bool, current: u32) -> Option<u32> {
    let mut bits = 0;
    for c in perms.chars() {
        bits |= match c {
            'r' => 0o444,
            'w' => 0o222,
            'x' => 0o111,
            'X' if dir || current & 0o111 != 0 => 0o111,
            'X' => 0,
            's' => 0o6000,
            't' => 0o1000,
            _ => return None,
        };
    }
    Some(bits)
}

/// Applies an octal (`750`) or symbolic (`u+x,go-w`, `a=r`) mode.
pub fn parse_mode(spec: &str, current: u32, dir: bool) -> Option<u32> {
    if spec.chars().all(|c| c.is_ascii_digit()) {
        return u32::from_str_radix(spec, 8).ok().filter(|m| *m <= 0o7777);
    }
    let mut mode = current;
    for clause in spec.split(',') {
        let at = clause.find(['+', '-', '='])?;
        let (who, rest) = clause.split_at(at);
        let (op, perms) = rest.split_at(1);
        let mask = who_bits(who);
        let bits = perm_bits(perms, dir, current)? & mask;
        mode = match op {
            "+" => mode | bits,
            "-" => mode & !bits,
            _ => (mode & !(mask & 0o777)) | bits,
        };
    }
    Some(mode)
}

pub fn resolve_owner(spec: &str) -> Result<(Option<u32>, Option<u32>)> {
    let (user, group) = match spec.split_once(':') {
        Some((u, g)) => (u, Some(g)),
        None => (spec, None),
    };
    let lookup_user = |u: &str| u.parse().ok().or_else(|| accounts::user(u).map(|x| x.uid)).ok_or(Error::NotFound);
    let lookup_group = |g: &str| g.parse().ok().or_else(|| accounts::group(g).map(|x| x.gid)).ok_or(Error::NotFound);
    let uid = if user.is_empty() { None } else { Some(lookup_user(user)?) };
    let gid = match group {
        Some("") => uid.and_then(accounts::user_by_uid).map(|u| u.gid),
        Some(g) => Some(lookup_group(g)?),
        None => None,
    };
    Ok((uid, gid))
}

/// `path` and, when `recursive`, everything below it.
pub fn walk(path: &str, recursive: bool, visit: &mut dyn FnMut(&str) -> Result<()>) -> Result<()> {
    visit(path)?;
    if recursive && fs::stat(path).is_ok_and(|s| s.is_dir()) {
        for e in fs::read_dir(path)? {
            walk(&format!("{}/{}", path.trim_end_matches('/'), e.name), true, visit)?;
        }
    }
    Ok(())
}

pub fn ps_table() -> String {
    let names = Names::load();
    let now = rt::time::now_ns();
    let mut out = String::from("  PID  PPID UŻYTKOWNIK  WĄTKI   CPU[s]  CZAS[s] STAN     NAZWA\n");
    let mut list = rt::dev::processes();
    list.sort_by_key(|p| p.pid);
    for p in list {
        let threads = p.threads + 1;
        let age = now.saturating_sub(p.started_ns) / 1_000_000_000;
        out.push_str(&format!(
            "{:>5} {:>5} {:<11} {:>5} {:>8}.{:01} {:>8} {:<8} {}\n",
            p.pid,
            p.parent,
            names.user(p.uid),
            threads,
            p.cpu_ns / 1_000_000_000,
            p.cpu_ns / 100_000_000 % 10,
            age,
            p.state_name(),
            p.name()
        ));
    }
    out
}

/// Ends the graphical session by stopping all of the user's processes; the
/// login manager notices and shows the login screen again.
pub fn end_session() {
    let me = rt::sys::pid() as u64;
    let uid = rt::cred::uid();
    if uid == 0 {
        return;
    }
    for p in rt::dev::processes() {
        if p.uid == uid && p.pid != me {
            let _ = rt::proc::kill(p.pid as usize, 0);
        }
    }
}
