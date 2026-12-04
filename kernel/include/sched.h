#ifndef KOSIX_SCHED_H
#define KOSIX_SCHED_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "kosix.h"
#include "memory.h"
#include "memremap.h"
#include "pmm.h"

#ifdef __cplusplus
extern "C" {
#endif

#ifndef SCHED_MAX_TASKS
#define SCHED_MAX_TASKS 256U
#endif

#ifndef SCHED_DEFAULT_TIMESLICE
#define SCHED_DEFAULT_TIMESLICE 10U
#endif

#ifndef SCHED_PRIO_LEVELS
#define SCHED_PRIO_LEVELS 8U
#endif

typedef enum sched_status {
  SCHED_OK = 0,
  SCHED_ERR_INVAL = -1,
  SCHED_ERR_FULL = -2,
  SCHED_ERR_EMPTY = -3,
  SCHED_ERR_STATE = -4,
  SCHED_ERR_NOMEM = -5,
} sched_status_t;

typedef enum task_state {
  TASK_UNUSED = 0,
  TASK_READY = 1,
  TASK_RUNNING = 2,
  TASK_BLOCKED = 3,
  TASK_ZOMBIE = 4,
} task_state_t;

typedef enum task_flags {
  TASK_FLAG_NONE = 0U,
  TASK_FLAG_KERNEL = (1U << 0),
  TASK_FLAG_USER = (1U << 1),
  TASK_FLAG_IDLE = (1U << 2),
  TASK_FLAG_PINNED = (1U << 3),
  TASK_FLAG_NEED_RESCHED = (1U << 4),
} task_flags_t;

typedef void (*task_entry_fn)(void *arg);

typedef struct cpu_context {
  uint64_t r15;
  uint64_t r14;
  uint64_t r13;
  uint64_t r12;
  uint64_t rbx;
  uint64_t rbp;
  uint64_t rsp;
  uint64_t rip;
  uint64_t rflags;
} cpu_context_t;

typedef struct task {
  uint64_t id;
  uint32_t cpu_id;
  task_state_t state;
  uint32_t flags;

  uint32_t priority;
  uint32_t base_priority;
  uint32_t timeslice;
  uint32_t timeslice_init;
  uint64_t vruntime;
  uint64_t wakeup_tick;
  int32_t exit_code;

  uintptr_t kernel_stack_base;
  uintptr_t kernel_stack_top;
  uintptr_t user_stack_top;
  uintptr_t cr3_or_satp;

  cpu_context_t ctx;
  void *arch_extra;
  void *arg;
  task_entry_fn entry;

  struct task *prev;
  struct task *next;
  struct task *wait_next;
} task_t;

typedef struct sched_stats {
  uint64_t ticks;
  uint64_t context_switches;
  uint64_t voluntary_yields;
  uint64_t preemptions;
  uint64_t idle_ticks;
  uint64_t runnable_tasks;
} sched_stats_t;

typedef uint64_t irq_state_t;

#define TASK_OFF_ID offsetof(task_t, id)
#define TASK_OFF_STATE offsetof(task_t, state)
#define TASK_OFF_FLAGS offsetof(task_t, flags)
#define TASK_OFF_TIMESLICE offsetof(task_t, timeslice)
#define TASK_OFF_KSTACK_TOP offsetof(task_t, kernel_stack_top)
#define TASK_OFF_ADDR_SPACE offsetof(task_t, cr3_or_satp)
#define TASK_OFF_CTX offsetof(task_t, ctx)
#define TASK_OFF_NEXT offsetof(task_t, next)

#define CTX_OFF_R15 offsetof(cpu_context_t, r15)
#define CTX_OFF_R14 offsetof(cpu_context_t, r14)
#define CTX_OFF_R13 offsetof(cpu_context_t, r13)
#define CTX_OFF_R12 offsetof(cpu_context_t, r12)
#define CTX_OFF_RBX offsetof(cpu_context_t, rbx)
#define CTX_OFF_RBP offsetof(cpu_context_t, rbp)
#define CTX_OFF_RSP offsetof(cpu_context_t, rsp)
#define CTX_OFF_RIP offsetof(cpu_context_t, rip)
#define CTX_OFF_RFLAGS offsetof(cpu_context_t, rflags)

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
_Static_assert(sizeof(uint64_t) == 8, "uint64_t must be 8 bytes");
_Static_assert(sizeof(task_state_t) == sizeof(int), "unexpected enum size");
_Static_assert(TASK_OFF_CTX < sizeof(task_t), "invalid ctx offset");
#endif

void sched_init(void);
void sched_init_ap(uint32_t cpu_id);
void sched_start(void) __attribute__((noreturn));

task_t *sched_task_create(task_entry_fn entry, void *arg, uint32_t priority,
                          uint32_t flags, size_t kernel_stack_size,
                          uintptr_t addr_space);

int sched_task_destroy(task_t *task);
void sched_exit(int32_t code) __attribute__((noreturn));

int sched_enqueue(task_t *task);
int sched_dequeue(task_t *task);
void sched_schedule(void);
void sched_tick(uint64_t now_ticks);
void sched_yield(void);

int sched_sleep_ticks(uint64_t ticks);
int sched_block_current(task_t **wait_queue_head);
int sched_wake_one(task_t **wait_queue_head);
int sched_wake_all(task_t **wait_queue_head);

task_t *sched_current(void);
task_t *sched_idle_task(uint32_t cpu_id);
task_t *sched_find_by_id(uint64_t id);
uint64_t sched_now_ticks(void);
void sched_get_stats(uint32_t cpu_id, sched_stats_t *out_stats);
void sched_dump_tasks(void);

void sched_arch_switch(task_t *prev, task_t *next);
void sched_arch_task_trampoline(void);

#ifdef __cplusplus
}
#endif

#endif
