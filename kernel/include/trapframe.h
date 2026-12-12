#ifndef TRAPFRAME_H
#define TRAPFRAME_H

#include <stdint.h>

struct trapframe {
    uint64_t r15, r14, r13, r12, r11, r10, r9, r8;
    uint64_t rbp, rdi, rsi, rdx, rcx, rbx, rax;
    uint64_t vec, err;
    uint64_t rip, cs, rflags, rsp, ss;
};

#define TRAP_SYSCALL 0x80
#define TRAP_PAGE_FAULT 14

#endif
