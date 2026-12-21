use alloc::vec::Vec;

use crate::fs::{Error, Result};
use crate::sys::*;

pub struct Exit {
    pub pid: usize,
    pub code: i32,
}

pub fn spawn(image: &[u8], args: &[&str], env: &[&str], stdio: Option<[i32; 3]>) -> Result<usize> {
    let mut block = Vec::new();
    block.extend_from_slice(&(args.len() as u32).to_le_bytes());
    block.extend_from_slice(&(env.len() as u32).to_le_bytes());
    for s in args.iter().chain(env) {
        block.extend_from_slice(s.as_bytes());
        block.push(0);
    }
    let map = stdio.as_ref().map_or(0, |m| m.as_ptr() as usize);
    let r = call5(SYS_PROC_SPAWN, image.as_ptr() as usize, image.len(), block.as_ptr() as usize, block.len(), map);
    if r < 0 { Err(Error::from_code(r)) } else { Ok(r as usize) }
}

/// Hardware access rights a process holds (kernel `CAP_*`).
pub const CAP_FB: u32 = 1 << 0;
pub const CAP_INPUT: u32 = 1 << 1;
pub const CAP_BLK: u32 = 1 << 2;
pub const CAP_POWER: u32 = 1 << 3;
pub const CAP_DEV: u32 = 1 << 4;

/// Like [`spawn`], but the child gets `caps`, which must be a subset of
/// the caller's own (a driver manager starting a driver).
pub fn spawn_with_caps(image: &[u8], args: &[&str], env: &[&str], caps: u32) -> Result<usize> {
    let r = call1(SYS_SPAWN_CAPS, caps as usize);
    if r < 0 {
        return Err(Error::from_code(r));
    }
    spawn(image, args, env, None)
}

pub fn wait(pid: Option<usize>, nonblock: bool) -> Result<Option<Exit>> {
    let mut code: i32 = 0;
    let target = pid.unwrap_or(usize::MAX);
    let r = call3(SYS_PROC_WAIT, target, &mut code as *mut i32 as usize, nonblock as usize);
    match r {
        E_AGAIN => Ok(None),
        r if r < 0 => Err(Error::from_code(r)),
        r => Ok(Some(Exit { pid: r as usize, code })),
    }
}

pub fn kill(pid: usize, code: i32) -> Result<()> {
    let r = call2(SYS_PROC_KILL, pid, code as usize);
    if r < 0 { Err(Error::from_code(r)) } else { Ok(()) }
}

pub const SCHED_NORMAL: i32 = 0;
pub const SCHED_FIFO: i32 = 1;
pub const SCHED_RR: i32 = 2;
pub const SCHED_BATCH: i32 = 3;
pub const SCHED_IDLE: i32 = 5;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct SchedParam {
    pub policy: i32,
    /// Real-time priority (1..99) for FIFO/RR, nice (-20..19) otherwise.
    pub priority: i32,
    pub runtime_ns: u64,
    pub vruntime_ns: u64,
    pub switches: u64,
    pub wait_ns: u64,
}

impl SchedParam {
    pub fn policy_name(&self) -> &'static str {
        match self.policy {
            SCHED_FIFO => "fifo",
            SCHED_RR => "rr",
            SCHED_BATCH => "batch",
            SCHED_IDLE => "idle",
            _ => "normal",
        }
    }
}

/// `pid` 0 means the calling process.
pub fn sched_set(pid: usize, policy: i32, priority: i32) -> Result<()> {
    let r = call3(SYS_SCHED_SET, pid, policy as usize, priority as isize as usize);
    if r < 0 { Err(Error::from_code(r)) } else { Ok(()) }
}

pub fn sched_get(pid: usize) -> Option<SchedParam> {
    let mut p = SchedParam::default();
    (call2(SYS_SCHED_GET, pid, &mut p as *mut SchedParam as usize) == 0).then_some(p)
}

/// Convenience: change only the nice value, keeping a fair policy.
pub fn nice(pid: usize, nice: i32) -> Result<()> {
    sched_set(pid, SCHED_NORMAL, nice)
}

const PT_INTERP: u32 = 3;

fn read_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn read_u64(b: &[u8], at: usize) -> Option<usize> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?) as usize)
}

/// The dynamic loader named by an ELF image's PT_INTERP header, if any.
pub fn interpreter(image: &[u8]) -> Option<&str> {
    if image.get(4) != Some(&2) {
        return None;
    }
    let phoff = read_u64(image, 32)?;
    let phentsize = read_u16(image, 54)? as usize;
    let phnum = read_u16(image, 56)? as usize;
    (0..phnum).find_map(|i| {
        let at = phoff + i * phentsize;
        if read_u32(image, at)? != PT_INTERP {
            return None;
        }
        let offset = read_u64(image, at + 8)?;
        let length = read_u64(image, at + 32)?;
        let name = image.get(offset..offset + length)?;
        core::str::from_utf8(name).ok().map(|s| s.trim_end_matches('\0'))
    })
}
