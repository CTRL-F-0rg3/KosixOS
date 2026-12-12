#ifndef KOSIX_KSYMS_H
#define KOSIX_KSYMS_H
#include <stdbool.h>
#include <stdint.h>

struct ksym {
  uint64_t addr;
  const char *name;
};

struct trapframe;
struct proc;

/* Name of the kernel function containing addr, NULL when unknown. */
const char *ksym_lookup(uint64_t addr, uint64_t *offset);
/* Prints rip (when nonzero) and the frame-pointer chain starting at rbp;
   rsp, when nonzero, bounds the walk to that stack. */
void backtrace(uint64_t rbp, uint64_t rip, uint64_t rsp);
/* Kernel exception: full report on the panic screen, never returns. */
__attribute__((noreturn)) void crash_kernel(const struct trapframe *tf, const char *name);
/* A process died from an exception or a failed exit: report in the log
   and in a box on the screen. tf is NULL for a plain exit. */
void crash_process(struct proc *p, const struct trapframe *tf, const char *name, int code);
#endif
