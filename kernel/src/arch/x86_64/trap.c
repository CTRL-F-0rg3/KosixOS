#include "dev/devio.h"
#include "arch.h"
#include "console.h"
#include "dev/usb.h"
#include "mm/vmm.h"
#include "proc.h"
#include "x86.h"

static const char *const g_names[32] = {
    "divide error", "debug", "nmi", "breakpoint", "overflow", "bound range",
    "invalid opcode", "device not available", "double fault", "coproc overrun",
    "invalid tss", "segment not present", "stack fault", "general protection",
    "page fault", "reserved", "x87 fault", "alignment check", "machine check",
    "simd fault", "virtualization", "control protection", "reserved", "reserved",
    "reserved", "reserved", "reserved", "reserved", "hypervisor injection",
    "vmm communication", "security", "reserved"};

static void dump(const struct trapframe *tf) {
  kprintf("  rip=%p cs=%lx rflags=%lx rsp=%p err=%lx cr2=%p\n", (void *)tf->rip, tf->cs, tf->rflags,
          (void *)tf->rsp, tf->err, (void *)read_cr2());
  kprintf("  rax=%p rbx=%p rcx=%p rdx=%p\n", (void *)tf->rax, (void *)tf->rbx, (void *)tf->rcx,
          (void *)tf->rdx);
  kprintf("  rsi=%p rdi=%p rbp=%p\n", (void *)tf->rsi, (void *)tf->rdi, (void *)tf->rbp);
}

static void exception(struct trapframe *tf) {
  proc_t *p = proc_current();
  bool user = (tf->cs & 3) == 3;
  bool user_fault = tf->vec == 14 && read_cr2() < USER_SPACE_END && p->space != vmm_kernel_space();
  if (user || user_fault) {
    kprintf("[trap] %s in %s pid=%d\n", g_names[tf->vec], p->name, p->pid);
    dump(tf);
    proc_kill_current(-(int)tf->vec - 1);
    return;
  }
  kprintf("[trap] kernel %s\n", g_names[tf->vec]);
  dump(tf);
  panic("unrecoverable kernel exception");
}

struct trapframe *trap_dispatch(struct trapframe *tf) {
  if (tf->vec == TRAP_SYSCALL) {
    syscall_dispatch(tf);
  } else if (tf->vec >= IRQ_BASE && tf->vec < IRQ_BASE + 16) {
    unsigned irq = (unsigned)(tf->vec - IRQ_BASE);
    if (irq == 0) {
      proc_tick();
      usb_poll();
    } else {
      irq_fire(irq);
    }
    pic_eoi(irq);
  } else {
    exception(tf);
  }
  return proc_schedule(tf);
}
