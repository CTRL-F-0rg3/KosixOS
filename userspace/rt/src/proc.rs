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

pub fn wait(pid: Option<usize>, nonblock: bool) -> Result<Option<Exit>> {
    let mut code: i32 = 0;
    let target = pid.map_or(usize::MAX, |p| p);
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
