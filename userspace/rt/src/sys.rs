#[cfg(target_arch = "x86_64")]
#[inline(always)]
pub unsafe fn syscall6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    unsafe {
        core::arch::asm!(
            "syscall",
            inlateout("rax") nr as isize => ret,
            in("rdi") a0, in("rsi") a1, in("rdx") a2,
            in("r10") a3, in("r8") a4, in("r9") a5,
            lateout("rcx") _, lateout("r11") _,
            options(nostack)
        );
    }
    ret
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
pub unsafe fn syscall6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    unsafe {
        core::arch::asm!(
            "svc #0",
            in("x8") nr,
            inlateout("x0") a0 as isize => ret,
            in("x1") a1, in("x2") a2, in("x3") a3, in("x4") a4, in("x5") a5,
            options(nostack)
        );
    }
    ret
}

#[cfg(target_arch = "riscv64")]
#[inline(always)]
pub unsafe fn syscall6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    unsafe {
        core::arch::asm!(
            "ecall",
            in("a7") nr,
            inlateout("a0") a0 as isize => ret,
            in("a1") a1, in("a2") a2, in("a3") a3, in("a4") a4, in("a5") a5,
            options(nostack)
        );
    }
    ret
}

pub const SYS_EXIT: usize = 0;
pub const SYS_YIELD: usize = 1;
pub const SYS_DEBUG_WRITE: usize = 2;
pub const SYS_GETPID: usize = 3;
pub const SYS_SLEEP_NS: usize = 5;
pub const SYS_TIME_NS: usize = 6;
pub const SYS_VM_MAP: usize = 7;
pub const SYS_VM_UNMAP: usize = 8;
pub const SYS_PROC_SPAWN: usize = 10;
pub const SYS_PROC_WAIT: usize = 11;
pub const SYS_PROC_KILL: usize = 12;
pub const SYS_EP_CREATE: usize = 15;
pub const SYS_EP_DESTROY: usize = 16;
pub const SYS_IPC_SEND: usize = 17;
pub const SYS_IPC_RECV: usize = 18;
pub const SYS_IPC_CALL: usize = 19;
pub const SYS_IPC_REPLY: usize = 20;
pub const SYS_SHM_CREATE: usize = 26;
pub const SYS_SHM_MAP: usize = 27;
pub const SYS_SHM_UNMAP: usize = 28;
pub const SYS_EP_LOOKUP: usize = 32;
pub const SYS_FB_INFO: usize = 33;
pub const SYS_FB_MAP: usize = 34;
pub const SYS_INPUT_READ: usize = 35;
pub const SYS_BLK_INFO: usize = 36;
pub const SYS_BLK_READ: usize = 37;
pub const SYS_CLOCK_REALTIME: usize = 38;
pub const SYS_SYSINFO: usize = 39;
pub const SYS_BLK_WRITE: usize = 40;
pub const SYS_BLK_FLUSH: usize = 41;
pub const SYS_POWER: usize = 42;
pub const SYS_PROC_INFO: usize = 43;
pub const SYS_SCHEME_CREATE: usize = 44;
pub const SYS_SCHEME_RECV: usize = 45;
pub const SYS_SCHEME_REPLY: usize = 46;
pub const SYS_SCHEME_LIST: usize = 47;
pub const SYS_OPEN: usize = 48;
pub const SYS_READ: usize = 49;
pub const SYS_WRITE: usize = 50;
pub const SYS_SEEK: usize = 51;
pub const SYS_CLOSE: usize = 52;
pub const SYS_FSTAT: usize = 53;
pub const SYS_FSYNC: usize = 54;
pub const SYS_UNLINK: usize = 55;
pub const SYS_MKDIR: usize = 56;
pub const SYS_RENAME: usize = 57;
pub const SYS_DUP: usize = 58;
pub const SYS_SCHEME_FD: usize = 59;
pub const SYS_FCALL: usize = 60;
pub const SYS_FTRUNCATE: usize = 61;
pub const SYS_FS_BASE: usize = 62;
pub const SYS_VT: usize = 63;
pub const SYS_PCI_LIST: usize = 64;
pub const SYS_PCI_CFG: usize = 65;
pub const SYS_DEV_MAP: usize = 66;
pub const SYS_PIO: usize = 67;
pub const SYS_IRQ: usize = 68;
pub const SYS_INPUT_PUSH: usize = 69;
pub const SYS_SCHED_SET: usize = 70;
pub const SYS_SCHED_GET: usize = 71;
pub const SYS_DMA_ALLOC: usize = 72;
pub const SYS_BLK_COUNT: usize = 73;
pub const SYS_ACPI_TABLE: usize = 74;
pub const SYS_SHM_PHYS: usize = 75;
pub const SYS_KLOG: usize = 76;
pub const SYS_EXEC: usize = 81;
pub const SYS_CRED_GET: usize = 87;
pub const SYS_CRED_SET: usize = 88;
pub const SYS_GETPPID: usize = 89;
pub const SYS_FOREIGN_ENTRY: usize = 90;
pub const SYS_BLK_UNLOCK: usize = 91;
pub const SYS_USB_LIST: usize = 92;
pub const SYS_PKT_LIST: usize = 93;
pub const SYS_PKT_SEND: usize = 94;
pub const SYS_PKT_RECV: usize = 95;
pub const SYS_FD_PASS: usize = 96;
pub const SYS_GS_BASE: usize = 97;
pub const SYS_SPAWN_CAPS: usize = 98;

pub const E_AGAIN: isize = -6;
pub const E_DEAD: isize = -7;
pub const E_TIMEDOUT: isize = -9;

#[inline(always)]
pub fn call0(nr: usize) -> isize {
    unsafe { syscall6(nr, 0, 0, 0, 0, 0, 0) }
}

#[inline(always)]
pub fn call1(nr: usize, a0: usize) -> isize {
    unsafe { syscall6(nr, a0, 0, 0, 0, 0, 0) }
}

#[inline(always)]
pub fn call2(nr: usize, a0: usize, a1: usize) -> isize {
    unsafe { syscall6(nr, a0, a1, 0, 0, 0, 0) }
}

#[inline(always)]
pub fn call3(nr: usize, a0: usize, a1: usize, a2: usize) -> isize {
    unsafe { syscall6(nr, a0, a1, a2, 0, 0, 0) }
}

#[inline(always)]
pub fn call4(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize) -> isize {
    unsafe { syscall6(nr, a0, a1, a2, a3, 0, 0) }
}

#[inline(always)]
pub fn call5(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize) -> isize {
    unsafe { syscall6(nr, a0, a1, a2, a3, a4, 0) }
}

#[inline(always)]
pub fn call6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    unsafe { syscall6(nr, a0, a1, a2, a3, a4, a5) }
}

pub fn exit(code: usize) -> ! {
    call1(SYS_EXIT, code);
    loop {
        core::hint::spin_loop();
    }
}

pub fn yield_now() {
    call0(SYS_YIELD);
}

pub fn debug_write(buf: &[u8]) -> isize {
    call2(SYS_DEBUG_WRITE, buf.as_ptr() as usize, buf.len())
}

/// The newest part of the kernel log (everything printed since boot).
pub fn klog() -> alloc::vec::Vec<u8> {
    let mut buf = alloc::vec![0u8; 128 * 1024];
    let n = call2(SYS_KLOG, buf.as_mut_ptr() as usize, buf.len());
    buf.truncate(n.max(0) as usize);
    buf
}

pub fn pid() -> usize {
    call0(SYS_GETPID) as usize
}

pub fn vm_map(len: usize, flags: usize) -> isize {
    call3(SYS_VM_MAP, 0, len, flags)
}

pub fn vm_unmap(addr: usize, len: usize) -> isize {
    call2(SYS_VM_UNMAP, addr, len)
}
