use crate::sys::*;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct FbInfo {
    pub phys: u64,
    pub width: u64,
    pub height: u64,
    pub pitch: u64,
    pub bpp: u64,
}

pub fn fb_info() -> Option<FbInfo> {
    let mut info = FbInfo::default();
    (call1(SYS_FB_INFO, &mut info as *mut FbInfo as usize) == 0).then_some(info)
}

pub fn fb_map() -> Option<usize> {
    let r = call0(SYS_FB_MAP);
    (r > 0).then_some(r as usize)
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct InputEvent {
    pub kind: u8,
    pub reserved: u8,
    pub code: u16,
    pub value: i32,
}

pub const INPUT_KEY: u8 = 1;
pub const INPUT_REL: u8 = 2;
pub const INPUT_ABS: u8 = 3;
pub const INPUT_BTN: u8 = 4;
pub const INPUT_VT: u8 = 5;

pub const VT_FIRST: usize = 1;
pub const VT_GRAPHICS: usize = 7;
pub const VT_TEXT_MASK: u32 = 0x7e;

pub fn vt_active() -> usize {
    let r = call1(SYS_VT, 0);
    if r > 0 { r as usize } else { VT_GRAPHICS }
}

pub fn vt_switch(vt: usize) -> bool {
    call2(SYS_VT, 1, vt) == 0
}

pub fn vt_bind(mask: u32) -> bool {
    call2(SYS_VT, 2, mask as usize) == 0
}

pub fn input_read(buf: &mut [InputEvent], timeout_ns: u64) -> usize {
    let r = call3(SYS_INPUT_READ, buf.as_mut_ptr() as usize, buf.len(), timeout_ns as usize);
    if r > 0 { r as usize } else { 0 }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BlkInfo {
    pub sectors: u64,
    pub sector_size: u64,
    pub model: [u8; 48],
}

pub fn blk_info(dev: u32) -> Option<BlkInfo> {
    let mut info = BlkInfo { sectors: 0, sector_size: 0, model: [0; 48] };
    (call2(SYS_BLK_INFO, dev as usize, &mut info as *mut BlkInfo as usize) == 0).then_some(info)
}

pub fn blk_read(dev: u32, lba: u64, buf: &mut [u8]) -> bool {
    let sectors = buf.len() / 512;
    sectors > 0 && call4(SYS_BLK_READ, dev as usize, lba as usize, sectors, buf.as_mut_ptr() as usize) == sectors as isize
}

pub fn blk_write(dev: u32, lba: u64, buf: &[u8]) -> bool {
    let sectors = buf.len() / 512;
    sectors > 0 && call4(SYS_BLK_WRITE, dev as usize, lba as usize, sectors, buf.as_ptr() as usize) == sectors as isize
}

pub fn blk_flush(dev: u32) -> bool {
    call1(SYS_BLK_FLUSH, dev as usize) == 0
}

pub const POWER_OFF: usize = 1;
pub const POWER_REBOOT: usize = 2;

pub fn power(op: usize) -> isize {
    call1(SYS_POWER, op)
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct ProcInfo {
    pub pid: u64,
    pub state: u64,
    pub caps: u64,
    pub name: [u8; 16],
}

impl ProcInfo {
    pub fn name(&self) -> &str {
        let len = self.name.iter().position(|&b| b == 0).unwrap_or(self.name.len());
        core::str::from_utf8(&self.name[..len]).unwrap_or("?")
    }

    pub fn state_name(&self) -> &'static str {
        match self.state {
            1 => "gotowy",
            2 => "działa",
            3 => "czeka",
            4 => "zombie",
            _ => "?",
        }
    }
}

pub fn processes() -> alloc::vec::Vec<ProcInfo> {
    let mut out = alloc::vec::Vec::new();
    let mut cursor = 0;
    loop {
        let mut info = ProcInfo::default();
        let r = call2(SYS_PROC_INFO, cursor, &mut info as *mut ProcInfo as usize);
        if r <= 0 {
            return out;
        }
        out.push(info);
        cursor = r as usize;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct SysInfo {
    pub mem_total: u64,
    pub mem_free: u64,
    pub uptime_ns: u64,
    pub procs: u64,
}

pub fn sysinfo() -> SysInfo {
    let mut info = SysInfo::default();
    call1(SYS_SYSINFO, &mut info as *mut SysInfo as usize);
    info
}
