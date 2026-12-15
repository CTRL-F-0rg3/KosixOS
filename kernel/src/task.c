/*
 * Kernel threads on top of the process table: a kthread is a proc slot that
 * runs in ring 0 on the kernel address space. Blocking goes through the same
 * proc_block()/proc_wake() path as user processes; switching away is forced
 * with the VEC_YIELD software interrupt so that the normal trap path saves
 * the thread's frame on its own kernel stack.
 */
#include "tsk.h"
#include "arch.h"
#include "console.h"
#include "proc.h"
#include "sched.h"
#include "x86.h"

static void switch_away(void) { __asm__ volatile("int %0" : : "i"(VEC_YIELD) : "memory"); }

static __attribute__((noreturn)) void kthread_entry(uint64_t fn, uint64_t arg) {
  ((kthread_fn)fn)((void *)arg);
  kthread_exit(0);
}

int kthread_create(const char *name, kthread_fn fn, void *arg, int policy, int priority) {
  if (fn == NULL) return -1;
  proc_t *p = proc_create_kthread(name, (uint64_t)kthread_entry, (uint64_t)fn, (uint64_t)arg);
  if (p == NULL) return -2;
  if (policy != SCHED_NORMAL || priority != 0) {
    if (sched_setscheduler(p, policy, priority) != 0) kprintf("[kthread] %s: invalid policy %d/%d\n", name, policy, priority);
  }
  kprintf("[kthread] %s pid=%d\n", name, p->pid);
  return p->pid;
}

bool kthread_is_current(void) {
  proc_t *p = proc_current();
  return p != NULL && p->kthread;
}

void kthread_yield(void) {
  uint64_t f = irq_save();
  sched_yield_current(proc_current());
  switch_away();
  irq_restore(f);
}

void kthread_sleep_ticks(uint64_t ticks) {
  if (ticks == 0) {
    kthread_yield();
    return;
  }
  uint64_t f = irq_save();
  proc_block(proc_current(), W_SLEEP, 0, time_ticks() + ticks);
  switch_away();
  irq_restore(f);
}

void kthread_sleep_ms(uint64_t ms) {
  uint64_t ticks = ms * PROC_TICK_HZ / 1000ULL;
  kthread_sleep_ticks(ticks == 0 ? 1 : ticks);
}

void kthread_wait(volatile bool *event, uint64_t ms) {
  uint64_t f = irq_save();
  if (!*event) {
    uint64_t deadline = ms == 0 ? 0 : time_ticks() + (ms * PROC_TICK_HZ + 999ULL) / 1000ULL;
    proc_block(proc_current(), W_SLEEP, (uint64_t)event, deadline);
    switch_away();
  }
  *event = false;
  irq_restore(f);
}

void kthread_signal(volatile bool *event) {
  uint64_t f = irq_save();
  *event = true;
  proc_wake_waiting(W_SLEEP, (uint64_t)event);
  irq_restore(f);
}

void kthread_exit(int code) {
  (void)irq_save(); /* never restored: the thread does not come back */
  proc_kill_current(code);
  switch_away();
  panic("kthread_exit: zombie thread resumed");
}
