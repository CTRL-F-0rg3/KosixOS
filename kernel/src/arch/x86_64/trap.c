#include "dev/devio.h"
#include "dev/pci.h"
#include "arch.h"
#include "console.h"
#include "ksyms.h"
#include "mm/vmm.h"
#include "proc.h"
#include "fault.h"
#include "power.h"
#include "smp.h"
#include "x86.h"

static const char *const g_names[32] = {
    "divide error", "debug", "nmi", "breakpoint", "overflow", "bound range",
    "invalid opcode", "device not available", "double fault", "coproc overrun",
    "invalid tss", "segment not present", "stack fault", "general protection",
    "page fault", "reserved", "x87 fault", "alignment check", "machine check",
    "simd fault", "virtualization", "control protection", "reserved", "reserved",
    "reserved", "reserved", "reserved", "reserved", "hypervisor injection",
    "vmm communication", "security", "reserved"};

static void exception(struct trapframe *tf) {
  proc_t *p = proc_current();
  bool user = (tf->cs & 3) == 3;
  bool user_fault = tf->vec == 14 && read_cr2() < USER_SPACE_END && p->space != vmm_kernel_space();
  bool not_present = (tf->err & 1) == 0;
  if (user_fault && not_present && vmm_fault_in(p->space, read_cr2())) return;
  if (user && fault_deliver(tf, tf->vec == TRAP_PAGE_FAULT ? read_cr2() : tf->rip)) return;
  if (user || user_fault) {
    crash_process(p, tf, g_names[tf->vec], 0);
    proc_kill_current(-(int)tf->vec - 1);
    return;
  }
  crash_kernel(tf, g_names[tf->vec]);
}

struct trapframe *trap_dispatch(struct trapframe *tf) {
  uint64_t vec = tf->vec;
  /* power_init() probes registers before the process table exists. */
  if (power_msr_fault(tf)) {
    this_cpu()->trap_nolock++;
    return tf;
  }
  smp_poll_ipis();
  /* TLB shootdowns and NMIs must not wait for the BKL: the CPU that sent
     them may be holding it. */
  if (vec == 2 || vec == VEC_TLB || vec == VEC_HALT) {
    smp_handle_ipi(vec);
    this_cpu()->trap_nolock++;
    return tf;
  }
  bkl_lock();
  proc_t *cur = proc_current();
  if (cur->state == P_ZOMBIE && (vec == TRAP_SYSCALL || vec < 32)) {
    /* Killed from another CPU while it was entering the kernel. */
    return proc_schedule(tf);
  }
  if (vec == TRAP_SYSCALL) {
    syscall_dispatch(tf);
  } else if (vec == VEC_TIMER) {
    proc_tick();
    apic_eoi();
  } else if (vec >= IRQ_BASE && vec < IRQ_BASE + IRQ_LINES) {
    unsigned irq = (unsigned)(vec - IRQ_BASE);
    if (irq == 0 && !apic_active()) {
      proc_tick();
    } else if ((irq == 7 || irq == 15) && !apic_active() && irq_spurious(irq)) {
      return proc_schedule(tf);
    } else {
      irq_fire(irq);
    }
    irq_line_eoi(irq);
  } else if (vec == VEC_YIELD) {
    proc_request_resched();
  } else if (vec == VEC_RESCHED) {
    sched_set_need_resched();
    apic_eoi();
  } else if (vec >= VEC_MSI_BASE && vec < VEC_MSI_BASE + VEC_MSI_COUNT) {
    pci_msi_dispatch((unsigned)vec);
  } else if (vec == VEC_SPURIOUS) {
    return tf;
  } else if (vec < 32) {
    exception(tf);
  } else {
    apic_eoi();
  }
  return proc_schedule(tf);
}
