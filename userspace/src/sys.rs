#[cfg(target_arch = "x86_64")]
#[inline(always)]
pub unsafe fn syscall6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize { unsafe {
    let ret: isize;
    core::arch::asm!(
        "syscall",
        inlateout("rax") nr as isize => ret,
        in("rdi") a0, in("rsi") a1, in("rdx") a2,
        in("r10") a3, in("r8") a4, in("r9") a5,
        lateout("rcx") _, lateout("r11") _,
        options(nostack)
    );
    ret
}}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
pub unsafe fn syscall6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    core::arch::asm!(
        "svc #0",
        in("x8") nr,
        inlateout("x0") a0 as isize => ret,
        in("x1") a1, in("x2") a2, in("x3") a3, in("x4") a4, in("x5") a5,
        options(nostack)
    );
    ret
}

#[cfg(target_arch = "riscv64")]
#[inline(always)]
pub unsafe fn syscall6(nr: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    core::arch::asm!(
        "ecall",
        in("a7") nr,
        inlateout("a0") a0 as isize => ret,
        in("a1") a1, in("a2") a2, in("a3") a3, in("a4") a4, in("a5") a5,
        options(nostack)
    );
    ret
}

pub const SYS_EXIT: usize = 0;
pub const SYS_YIELD: usize = 1;
pub const SYS_DEBUG_WRITE: usize = 2;
pub const SYS_VM_MAP: usize = 7;

pub fn exit(code: usize) -> ! {
    unsafe { syscall6(SYS_EXIT, code, 0, 0, 0, 0, 0) };
    loop {}
}

pub fn debug_write(buf: &[u8]) -> isize {
    unsafe { syscall6(SYS_DEBUG_WRITE, buf.as_ptr() as usize, buf.len(), 0, 0, 0, 0) }
}

pub fn vm_map(len: usize, flags: usize) -> isize {
    unsafe { syscall6(SYS_VM_MAP, 0, len, flags, 0, 0, 0) }
}
