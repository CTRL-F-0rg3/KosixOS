use crate::sys::*;

pub const NONBLOCK: usize = 1 << 0;
pub const TIMEOUT: usize = 1 << 1;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Msg {
    pub label: u64,
    pub regs: [u64; 6],
    pub caps: [u64; 4],
    pub ncaps: u32,
    pub flags: u32,
    pub sender: u64,
}

impl Msg {
    pub fn new(label: u64, regs: &[u64]) -> Self {
        let mut m = Msg { label, ..Default::default() };
        m.regs[..regs.len()].copy_from_slice(regs);
        m
    }

    pub fn reply_to(&self, label: u64, regs: &[u64]) -> Self {
        let mut m = Msg::new(label, regs);
        m.sender = self.sender;
        m
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoint(usize);

impl Endpoint {
    pub fn create(name: &str) -> Result<Self, isize> {
        let r = call2(SYS_EP_CREATE, name.as_ptr() as usize, name.len());
        if r > 0 { Ok(Endpoint(r as usize)) } else { Err(r) }
    }

    pub fn destroy(self) {
        call1(SYS_EP_DESTROY, self.0);
    }

    pub fn recv_timeout(&self, timeout_ms: u64) -> Option<Msg> {
        let mut m = Msg::default();
        let r = call4(SYS_IPC_RECV, self.0, &mut m as *mut Msg as usize, TIMEOUT, (timeout_ms * 1_000_000) as usize);
        (r == 0).then_some(m)
    }

    pub fn lookup(name: &str) -> Option<Self> {
        let r = call2(SYS_EP_LOOKUP, name.as_ptr() as usize, name.len());
        (r > 0).then_some(Endpoint(r as usize))
    }

    pub fn wait_for(name: &str) -> Self {
        loop {
            if let Some(ep) = Self::lookup(name) {
                return ep;
            }
            crate::time::sleep_ms(5);
        }
    }

    pub fn send(&self, msg: &Msg) -> isize {
        call3(SYS_IPC_SEND, self.0, msg as *const Msg as usize, 0)
    }

    pub fn recv(&self) -> Result<Msg, isize> {
        let mut m = Msg::default();
        let r = call3(SYS_IPC_RECV, self.0, &mut m as *mut Msg as usize, 0);
        if r == 0 { Ok(m) } else { Err(r) }
    }

    pub fn try_recv(&self) -> Option<Msg> {
        let mut m = Msg::default();
        let r = call3(SYS_IPC_RECV, self.0, &mut m as *mut Msg as usize, NONBLOCK);
        (r == 0).then_some(m)
    }

    pub fn call(&self, msg: &Msg) -> Result<Msg, isize> {
        let mut reply = Msg::default();
        let r = call3(SYS_IPC_CALL, self.0, msg as *const Msg as usize, &mut reply as *mut Msg as usize);
        if r == 0 { Ok(reply) } else { Err(r) }
    }
}

pub fn reply(msg: &Msg) -> isize {
    call1(SYS_IPC_REPLY, msg as *const Msg as usize)
}

pub struct Shm {
    pub id: u64,
    pub addr: usize,
    pub len: usize,
}

impl Shm {
    pub fn create(len: usize) -> Option<Self> {
        let id = call1(SYS_SHM_CREATE, len);
        if id <= 0 {
            return None;
        }
        Self::map(id as u64, len)
    }

    pub fn map(id: u64, len: usize) -> Option<Self> {
        let addr = call1(SYS_SHM_MAP, id as usize);
        (addr > 0).then_some(Shm { id, addr: addr as usize, len })
    }

    /// Physical address of the (contiguous) segment; drivers only.
    pub fn phys(&self) -> Option<u64> {
        let mut phys: u64 = 0;
        let r = call2(SYS_SHM_PHYS, self.id as usize, &mut phys as *mut u64 as usize);
        (r > 0).then_some(phys)
    }

    pub fn as_u32_mut(&mut self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(self.addr as *mut u32, self.len / 4) }
    }

    pub fn as_u32(&self) -> &[u32] {
        unsafe { core::slice::from_raw_parts(self.addr as *const u32, self.len / 4) }
    }
}

impl Drop for Shm {
    fn drop(&mut self) {
        call2(SYS_SHM_UNMAP, self.id as usize, self.addr);
    }
}
