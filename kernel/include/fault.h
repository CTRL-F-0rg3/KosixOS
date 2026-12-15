#ifndef KOSIX_FAULT_H
#define KOSIX_FAULT_H

#include <stdbool.h>
#include <stdint.h>
#include "trapframe.h"

/* What a process sees when one of its threads faults: the interrupted
   registers, which exception it was and the FPU state, all on its stack. */
struct fault_frame {
  uint64_t r15, r14, r13, r12, r11, r10, r9, r8;
  uint64_t rbp, rdi, rsi, rdx, rcx, rbx, rax;
  uint64_t rip, rflags, rsp;
  uint64_t vec, err, addr, reserved;
  uint8_t fpu[512];
};

bool fault_deliver(struct trapframe *tf, uint64_t addr);
bool fault_return(struct trapframe *tf, uint64_t frame);
bool foreign_syscall_deliver(struct trapframe *tf);

#endif
