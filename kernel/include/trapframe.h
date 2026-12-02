#ifndef TRAPFRAME_H
#define TRAPFRAME_H

#include <stdint.h>

struct trapframe {
    uint64_t r15, r14, r13, r12, rbp, rbx;
    uint64_t r9, r8, r10, rdx, rsi, rdi;
    uint64_t rax;
    uint64_t rip, cs, rflags, rsp, ss;
};

#endif
