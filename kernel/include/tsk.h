#ifndef KOSIX_TSK_H
#define KOSIX_TSK_H

/*
 * Kernel threads. They are ordinary scheduler entities (proc slots with the
 * kernel address space and a ring 0 trap frame), so they are preemptible and
 * obey nice and real-time priorities like user processes.
 */

#include <stdbool.h>
#include <stdint.h>

typedef void (*kthread_fn)(void *arg);

/* Returns the pid of the new thread or a negative error. */
int kthread_create(const char *name, kthread_fn fn, void *arg, int policy, int priority);

void kthread_yield(void);
void kthread_sleep_ticks(uint64_t ticks);
void kthread_sleep_ms(uint64_t ms);
/* Sleeps until kthread_signal(event) or `ms` pass (0 = no time limit), then
   clears the event. An event signalled before the wait is not lost. */
void kthread_wait(volatile bool *event, uint64_t ms);
void kthread_signal(volatile bool *event);
__attribute__((noreturn)) void kthread_exit(int code);
bool kthread_is_current(void);

#endif
