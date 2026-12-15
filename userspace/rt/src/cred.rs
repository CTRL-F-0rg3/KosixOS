use crate::fs::{Error, Result};
use crate::sys::*;

pub const GROUPS: usize = 16;
const NEXT_SPAWN: usize = 1;

pub const ROOT: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cred {
    pub uid: u32,
    pub gid: u32,
    pub ngroups: u32,
    pub groups: [u32; GROUPS],
}

impl Cred {
    pub fn new(uid: u32, gid: u32, groups: &[u32]) -> Cred {
        let mut c = Cred { uid, gid, ..Cred::default() };
        for &g in groups.iter().take(GROUPS) {
            c.groups[c.ngroups as usize] = g;
            c.ngroups += 1;
        }
        c
    }

    pub fn groups(&self) -> &[u32] {
        &self.groups[..(self.ngroups as usize).min(GROUPS)]
    }

    pub fn is_root(&self) -> bool {
        self.uid == ROOT
    }

    pub fn in_group(&self, gid: u32) -> bool {
        self.gid == gid || self.groups().contains(&gid)
    }

    /// Whether these credentials grant `want` (a mask of 4 = read, 2 = write,
    /// 1 = execute/search) on an object with the given owner and mode.
    pub fn allows(&self, uid: u32, gid: u32, mode: u32, want: u32) -> bool {
        if self.is_root() {
            return want & 1 == 0 || mode & 0o111 != 0;
        }
        let bits = if self.uid == uid {
            mode >> 6
        } else if self.in_group(gid) {
            mode >> 3
        } else {
            mode
        };
        bits & want & 7 == want
    }
}

fn check(r: isize) -> Result<()> {
    if r < 0 { Err(Error::from_code(r)) } else { Ok(()) }
}

pub fn current() -> Cred {
    of(0).unwrap_or_default()
}

pub fn of(pid: usize) -> Option<Cred> {
    let mut c = Cred::default();
    (call2(SYS_CRED_GET, pid, &mut c as *mut Cred as usize) == 0).then_some(c)
}

pub fn uid() -> u32 {
    current().uid
}

pub fn is_root() -> bool {
    current().is_root()
}

/// Replaces the credentials of `pid` (0 = this process). Only root may change
/// another process or raise privileges; others may only drop groups.
pub fn set(pid: usize, c: &Cred) -> Result<()> {
    check(call3(SYS_CRED_SET, pid, c as *const Cred as usize, 0))
}

/// The next process spawned by this one starts with `c`.
pub fn set_for_next_spawn(c: &Cred) -> Result<()> {
    check(call3(SYS_CRED_SET, 0, c as *const Cred as usize, NEXT_SPAWN))
}

pub fn parent_pid() -> usize {
    call0(SYS_GETPPID).max(0) as usize
}
