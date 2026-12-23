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
/// A touchpad gesture: code is one of GESTURE_*, value the finger count.
pub const INPUT_GESTURE: u8 = 6;

pub const AXIS_HWHEEL: u16 = 3;

pub const GESTURE_SWIPE_LEFT: u16 = 0;
pub const GESTURE_SWIPE_RIGHT: u16 = 1;
pub const GESTURE_SWIPE_UP: u16 = 2;
pub const GESTURE_SWIPE_DOWN: u16 = 3;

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

/// Limits console switching (Alt+Fn and [`vt_switch`]) to the consoles in `mask`.
pub fn vt_allow(mask: u32) -> bool {
    call2(SYS_VT, 3, mask as usize) == 0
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
    pub flags: u64,
    pub kind: u64,
}

pub const BLK_READONLY: u64 = 1 << 0;
pub const BLK_RAM: u64 = 1 << 1;
pub const BLK_LIVE_MEDIUM: u64 = 1 << 2;
pub const BLK_REMOVABLE: u64 = 1 << 3;
pub const BLK_GONE: u64 = 1 << 4;

pub const BLK_KIND_RAM: u64 = 1;
pub const BLK_KIND_AHCI: u64 = 2;
pub const BLK_KIND_NVME: u64 = 3;
pub const BLK_KIND_SD: u64 = 4;
pub const BLK_KIND_USB: u64 = 5;

impl BlkInfo {
    pub fn model(&self) -> &str {
        let len = self.model.iter().position(|&b| b == 0).unwrap_or(self.model.len());
        core::str::from_utf8(&self.model[..len]).unwrap_or("?")
    }

    pub fn read_only(&self) -> bool {
        self.flags & BLK_READONLY != 0
    }

    pub fn live(&self) -> bool {
        self.flags & BLK_LIVE_MEDIUM != 0
    }
}

pub fn blk_count() -> u32 {
    let r = call0(SYS_BLK_COUNT);
    if r > 0 { r as u32 } else { 0 }
}

pub fn blk_info(dev: u32) -> Option<BlkInfo> {
    let mut info = BlkInfo { sectors: 0, sector_size: 0, model: [0; 48], flags: 0, kind: 0 };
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

/// Live system only: makes a physical disk writable, for the installer.
pub fn blk_unlock(dev: u32) -> bool {
    call1(SYS_BLK_UNLOCK, dev as usize) == 0
}

pub fn blk_flush(dev: u32) -> bool {
    call1(SYS_BLK_FLUSH, dev as usize) == 0
}

pub const POWER_OFF: usize = 1;
pub const POWER_REBOOT: usize = 2;

pub fn power(op: usize) -> isize {
    call1(SYS_POWER, op)
}

const POWER_INFO: usize = 3;
const POWER_PROFILE: usize = 4;
const POWER_DEEP_IDLE: usize = 5;
const POWER_WAKERS: usize = 6;

pub const PROFILE_SAVER: u32 = 0;
pub const PROFILE_BALANCED: u32 = 1;
pub const PROFILE_PERFORMANCE: u32 = 2;

pub const POWER_TICKLESS: u32 = 1 << 0;
pub const POWER_MWAIT: u32 = 1 << 1;
pub const POWER_HWP: u32 = 1 << 2;
pub const POWER_EPB: u32 = 1 << 3;
pub const POWER_EIST: u32 = 1 << 4;
pub const POWER_RAPL: u32 = 1 << 5;
pub const POWER_TEMP: u32 = 1 << 6;
pub const POWER_ARAT: u32 = 1 << 7;
pub const POWER_INVARIANT_TSC: u32 = 1 << 8;
pub const POWER_DEEP_IDLE_ON: u32 = 1 << 9;
pub const POWER_HYPERVISOR: u32 = 1 << 10;

/// CPU power state as the kernel reports it (kernel/include/power.h).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct PowerInfo {
    pub profile: u32,
    pub flags: u32,
    /// MWAIT hint of the idle state in use: C-state (bits 7:4, plus one) and sub-state.
    pub idle_hint: u32,
    pub cpus: u32,
    pub mhz: u32,
    pub min_mhz: u32,
    pub base_mhz: u32,
    pub max_mhz: u32,
    pub temp_c: i32,
    reserved: u32,
    pub energy_uj: u64,
    pub timer_irqs: u64,
    pub idle_ns: u64,
    pub uptime_ns: u64,
}

impl PowerInfo {
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

pub fn power_info() -> Option<PowerInfo> {
    let mut info = PowerInfo::default();
    (call2(SYS_POWER, POWER_INFO, &mut info as *mut PowerInfo as usize) == 0).then_some(info)
}

pub fn set_power_profile(profile: u32) -> isize {
    call2(SYS_POWER, POWER_PROFILE, profile as usize)
}

pub fn set_deep_idle(on: bool) -> isize {
    call2(SYS_POWER, POWER_DEEP_IDLE, on as usize)
}

/// A process and how many times a timeout has woken it since it started.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct PowerWaker {
    pub pid: u32,
    reserved: u32,
    pub wakeups: u64,
    pub name: [u8; 16],
}

impl PowerWaker {
    pub fn name(&self) -> &str {
        let len = self.name.iter().position(|&b| b == 0).unwrap_or(self.name.len());
        core::str::from_utf8(&self.name[..len]).unwrap_or("?")
    }
}

pub fn power_wakers(buf: &mut [PowerWaker]) -> usize {
    call3(SYS_POWER, POWER_WAKERS, buf.as_mut_ptr() as usize, buf.len()).max(0) as usize
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct ProcInfo {
    pub pid: u64,
    pub state: u64,
    pub caps: u64,
    pub name: [u8; 16],
    pub parent: u64,
    pub uid: u32,
    pub gid: u32,
    /// Extra threads of a process; 0 for single-threaded ones and for the
    /// thread entries themselves.
    pub threads: u64,
    pub cpu_ns: u64,
    pub started_ns: u64,
    pub nice: i64,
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
#[derive(Clone, Copy, Debug)]
pub struct SysInfo {
    pub mem_total: u64,
    pub mem_free: u64,
    pub uptime_ns: u64,
    pub procs: u64,
    pub cpus: u64,
    pub version: [u8; 48],
}

impl Default for SysInfo {
    fn default() -> Self {
        SysInfo { mem_total: 0, mem_free: 0, uptime_ns: 0, procs: 0, cpus: 0, version: [0; 48] }
    }
}

impl SysInfo {
    pub fn version(&self) -> &str {
        let end = self.version.iter().position(|&b| b == 0).unwrap_or(self.version.len());
        core::str::from_utf8(&self.version[..end]).unwrap_or("?")
    }
}

pub fn sysinfo() -> SysInfo {
    let mut info = SysInfo::default();
    call1(SYS_SYSINFO, &mut info as *mut SysInfo as usize);
    info
}
