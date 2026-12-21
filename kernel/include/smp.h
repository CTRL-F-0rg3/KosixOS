#ifndef KOSIX_SMP_H
#define KOSIX_SMP_H

/*
 * Symmetric multiprocessing.
 *
 * Every CPU runs user processes and kernel threads from the one global run
 * queue. Kernel code is serialised by a recursive big kernel lock (BKL):
 * each trap takes it on entry and drops it on the way back to the
 * interrupted context, and irq_save()/irq_restore() take it as well, so code
 * written for a single CPU (disable interrupts = exclusive access) stays
 * correct. Processes carry their own lock depth across context switches
 * (proc->lock_depth), the same scheme Linux used with its BKL.
 *
 * Device interrupts are routed to the bootstrap CPU; the other CPUs only see
 * their local timer and the IPIs below.
 */

#include <stdbool.h>
#include <stdint.h>

#define SMP_MAX_CPUS 32

#define VEC_RESCHED 0x82 /* IPI: re-run the scheduler on the target CPU */
#define VEC_TLB 0x83     /* IPI: flush the TLB and acknowledge */
#define VEC_HALT 0x84    /* IPI: stop (panic on another CPU) */

struct proc;

/* Field offsets 0, 8 and 16 are used by syscall_entry in isr.S. */
struct cpu {
  struct cpu *self;
  uint64_t kstack_top;
  uint64_t user_rsp;
  uint32_t index;
  uint32_t apic_id;
  struct proc *current;
  struct proc *idle;
  struct proc *sched_curr; /* running entity as seen by sched.c, NULL = idle */
  volatile bool need_resched;
  volatile bool online;
  volatile bool tlb_pending;
  uint32_t trap_nolock; /* traps on this CPU that did not take the BKL */
  uint64_t idle_since;
  uint64_t idle_ns;
  uint64_t ticks;
  uint32_t power_generation; /* profile last applied on this CPU */
  bool tickless;             /* the periodic tick is stopped while idle */
};

struct cpu *this_cpu(void);
struct cpu *cpu_at(unsigned index);
unsigned cpu_count(void);   /* CPUs that are online */
unsigned cpu_index(void);

/* Starts the application processors (Limine MP); each enters the scheduler. */
void smp_start(void);
void smp_ap_main(unsigned index);

/* Big kernel lock. Interrupts must be disabled by the caller. */
void bkl_lock(void);
void bkl_unlock(void);
uint32_t bkl_depth(void);
void bkl_set_depth(uint32_t depth);
bool bkl_held(void);
void bkl_trap_exit(void); /* called by trap_return */

/* Wakes `index` to look at its need_resched flag. */
void smp_resched(unsigned index);
/* Makes sure no CPU still caches a translation of `space` (0 = any). */
void smp_tlb_shootdown(uint64_t space);
void smp_poll_ipis(void);
/* Stops every other CPU; used by panic(). */
void smp_halt_others(void);
/* Handles VEC_TLB / VEC_HALT; true when the vector was one of them. */
bool smp_handle_ipi(uint64_t vec);

#endif
