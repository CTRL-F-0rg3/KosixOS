#include "sched.h"
#include "printk.h"

extern task_t g_tasks[SCHED_MAX_TASKS];
extern task_t *g_current_task;

typedef struct prio_queue {
  task_t *head;
  task_t *tail;
} prio_queue_t;

static prio_queue_t g_runq[SCHED_PRIO_LEVELS];
static task_t *g_sleep_head = NULL;
static task_t *g_idle_task = NULL;
static sched_stats_t g_stats;
static volatile uint64_t g_ticks = 0;
static bool g_sched_running = false;

static inline irq_state_t irq_save_disable(void) {
  irq_state_t flags = 0;
#if defined(__x86_64__)
  __asm__ volatile("pushfq; popq %0; cli" : "=r"(flags) : : "memory");
#endif
  return flags;
}

static inline void irq_restore(irq_state_t flags) {
#if defined(__x86_64__)
  __asm__ volatile("pushq %0; popfq" : : "r"(flags) : "memory", "cc");
#else
  (void)flags;
#endif
}

static void runq_push_back(prio_queue_t *q, task_t *t) {
  t->prev = q->tail;
  t->next = NULL;
  if (q->tail != NULL) {
    q->tail->next = t;
  } else {
    q->head = t;
  }
  q->tail = t;
}

static void runq_remove(prio_queue_t *q, task_t *t) {
  if (t->prev != NULL) {
    t->prev->next = t->next;
  } else if (q->head == t) {
    q->head = t->next;
  }

  if (t->next != NULL) {
    t->next->prev = t->prev;
  } else if (q->tail == t) {
    q->tail = t->prev;
  }

  t->prev = NULL;
  t->next = NULL;
}

static task_t *runq_pop_front(prio_queue_t *q) {
  task_t *t = q->head;
  if (t != NULL) {
    runq_remove(q, t);
  }
  return t;
}

static void idle_entry(void *arg) {
  (void)arg;
  for (;;) {
#if defined(__x86_64__)
    __asm__ volatile("sti; hlt");
#else
    sched_yield();
#endif
  }
}

static void reap_zombies(void) {
  for (size_t i = 0; i < SCHED_MAX_TASKS; ++i) {
    task_t *t = &g_tasks[i];
    if (t->state == TASK_ZOMBIE && t != g_current_task && t != g_idle_task) {
      sched_task_destroy(t);
    }
  }
}

static task_t *pick_next_task(void) {
  reap_zombies();
  for (uint32_t p = 0; p < SCHED_PRIO_LEVELS; ++p) {
    if (g_runq[p].head != NULL) {
      return runq_pop_front(&g_runq[p]);
    }
  }
  return g_idle_task;
}

int sched_enqueue(task_t *task) {
  if (task == NULL || task->state == TASK_UNUSED) {
    return SCHED_ERR_INVAL;
  }
  if ((task->flags & TASK_FLAG_IDLE) != 0U) {
    return SCHED_OK;
  }

  irq_state_t irq = irq_save_disable();
  uint32_t prio = (task->priority < SCHED_PRIO_LEVELS)
                      ? task->priority
                      : (SCHED_PRIO_LEVELS - 1U);
  runq_remove(&g_runq[prio], task);
  task->state = TASK_READY;
  task->flags &= ~TASK_FLAG_NEED_RESCHED;
  if (task->timeslice == 0U) {
    task->timeslice = (task->timeslice_init != 0U) ? task->timeslice_init
                                                   : SCHED_DEFAULT_TIMESLICE;
  }
  runq_push_back(&g_runq[prio], task);
  irq_restore(irq);
  return SCHED_OK;
}

int sched_dequeue(task_t *task) {
  if (task == NULL || task->state == TASK_UNUSED) {
    return SCHED_ERR_INVAL;
  }
  irq_state_t irq = irq_save_disable();
  for (uint32_t p = 0; p < SCHED_PRIO_LEVELS; ++p) {
    runq_remove(&g_runq[p], task);
  }
  irq_restore(irq);
  return SCHED_OK;
}

void sched_init(void) {
  irq_state_t irq = irq_save_disable();

  for (uint32_t p = 0; p < SCHED_PRIO_LEVELS; ++p) {
    g_runq[p].head = NULL;
    g_runq[p].tail = NULL;
  }
  g_sleep_head = NULL;
  g_ticks = 0;
  g_sched_running = false;
  g_stats = (sched_stats_t){0};

  if (g_idle_task == NULL) {
    g_idle_task = sched_task_create(idle_entry, NULL, SCHED_PRIO_LEVELS - 1U,
                                    TASK_FLAG_KERNEL | TASK_FLAG_IDLE, 4096U,
                                    0U);
  }

  irq_restore(irq);
}

void sched_init_ap(uint32_t cpu_id) {
  (void)cpu_id;
}

void sched_start(void) {
  irq_state_t irq = irq_save_disable();
  g_sched_running = true;

  task_t *first = pick_next_task();
  if (first == NULL) {
    irq_restore(irq);
    for (;;) {
#if defined(__x86_64__)
      __asm__ volatile("cli; hlt");
#endif
    }
  }

  first->state = TASK_RUNNING;
  g_current_task = first;
  g_stats.context_switches++;

  task_t dummy_prev = {0};
  sched_arch_switch(&dummy_prev, first);

  irq_restore(irq);
  for (;;) {
  }
}

void sched_schedule(void) {
  if (!g_sched_running) {
    return;
  }

  irq_state_t irq = irq_save_disable();
  task_t *prev = g_current_task;

  if (prev != NULL && prev != g_idle_task) {
    if (prev->state == TASK_RUNNING) {
      prev->state = TASK_READY;
      if (prev->timeslice == 0U) {
        prev->timeslice = (prev->timeslice_init != 0U)
                              ? prev->timeslice_init
                              : SCHED_DEFAULT_TIMESLICE;
      }
      uint32_t prio = (prev->priority < SCHED_PRIO_LEVELS)
                          ? prev->priority
                          : (SCHED_PRIO_LEVELS - 1U);
      runq_push_back(&g_runq[prio], prev);
    }
  }

  task_t *next = pick_next_task();
  if (next == NULL) {
    next = g_idle_task;
  }

  if (prev == next) {
    if (next != NULL) {
      next->state = TASK_RUNNING;
      next->flags &= ~TASK_FLAG_NEED_RESCHED;
    }
    irq_restore(irq);
    return;
  }

  next->state = TASK_RUNNING;
  next->flags &= ~TASK_FLAG_NEED_RESCHED;
  g_current_task = next;
  g_stats.context_switches++;

  if (prev != NULL) {
    sched_arch_switch(prev, next);
  }

  irq_restore(irq);
}

void sched_yield(void) {
  if (!g_sched_running || g_current_task == NULL) {
    return;
  }
  g_stats.voluntary_yields++;
  if (g_current_task != g_idle_task) {
    g_current_task->timeslice = 0U;
  }
  sched_schedule();
}

void sched_tick(uint64_t now_ticks) {
  g_ticks = now_ticks;
  g_stats.ticks = now_ticks;

  /* Wybudzanie uśpionych zadań */
  task_t **pp = &g_sleep_head;
  while (*pp != NULL) {
    task_t *t = *pp;
    if (t->state == TASK_UNUSED) {
      *pp = t->wait_next;
      t->wait_next = NULL;
      continue;
    }
    if (now_ticks >= t->wakeup_tick) {
      *pp = t->wait_next;
      t->wait_next = NULL;
      t->wakeup_tick = 0;
      sched_enqueue(t);
    } else {
      pp = &t->wait_next;
    }
  }

  task_t *cur = g_current_task;
  if (cur == NULL || !g_sched_running) {
    return;
  }

  if (cur == g_idle_task) {
    g_stats.idle_ticks++;
    if (g_runq[0].head != NULL || g_runq[1].head != NULL) {
      cur->flags |= TASK_FLAG_NEED_RESCHED;
    }
    return;
  }

  cur->vruntime++;
  if (cur->timeslice > 0U) {
    cur->timeslice--;
  }
  if (cur->timeslice == 0U) {
    g_stats.preemptions++;
    cur->flags |= TASK_FLAG_NEED_RESCHED;
  }
}

int sched_sleep_ticks(uint64_t ticks) {
  if (ticks == 0) {
    sched_yield();
    return SCHED_OK;
  }
  task_t *cur = g_current_task;
  if (cur == NULL || cur == g_idle_task) {
    return SCHED_ERR_STATE;
  }

  irq_state_t irq = irq_save_disable();
  cur->wakeup_tick = g_ticks + ticks;
  cur->state = TASK_BLOCKED;
  cur->wait_next = g_sleep_head;
  g_sleep_head = cur;
  irq_restore(irq);

  sched_schedule();
  return SCHED_OK;
}

int sched_block_current(task_t **wait_queue_head) {
  if (wait_queue_head == NULL) {
    return SCHED_ERR_INVAL;
  }
  task_t *cur = g_current_task;
  if (cur == NULL || cur == g_idle_task) {
    return SCHED_ERR_STATE;
  }

  irq_state_t irq = irq_save_disable();
  cur->state = TASK_BLOCKED;
  cur->wait_next = *wait_queue_head;
  *wait_queue_head = cur;
  irq_restore(irq);

  sched_schedule();
  return SCHED_OK;
}

int sched_wake_one(task_t **wait_queue_head) {
  if (wait_queue_head == NULL) {
    return SCHED_ERR_INVAL;
  }

  irq_state_t irq = irq_save_disable();
  task_t *t = *wait_queue_head;
  if (t == NULL) {
    irq_restore(irq);
    return SCHED_ERR_EMPTY;
  }
  *wait_queue_head = t->wait_next;
  t->wait_next = NULL;
  irq_restore(irq);

  return sched_enqueue(t);
}

int sched_wake_all(task_t **wait_queue_head) {
  if (wait_queue_head == NULL) {
    return SCHED_ERR_INVAL;
  }

  irq_state_t irq = irq_save_disable();
  task_t *list = *wait_queue_head;
  *wait_queue_head = NULL;
  irq_restore(irq);

  if (list == NULL) {
    return SCHED_ERR_EMPTY;
  }

  while (list != NULL) {
    task_t *next = list->wait_next;
    list->wait_next = NULL;
    sched_enqueue(list);
    list = next;
  }
  return SCHED_OK;
}

task_t *sched_idle_task(uint32_t cpu_id) {
  (void)cpu_id;
  return g_idle_task;
}

uint64_t sched_now_ticks(void) {
  return g_ticks;
}

void sched_get_stats(uint32_t cpu_id, sched_stats_t *out_stats) {
  (void)cpu_id;
  if (out_stats == NULL) {
    return;
  }
  uint64_t runnable = 0;
  for (size_t i = 0; i < SCHED_MAX_TASKS; ++i) {
    if (g_tasks[i].state == TASK_READY || g_tasks[i].state == TASK_RUNNING) {
      runnable++;
    }
  }
  *out_stats = g_stats;
  out_stats->runnable_tasks = runnable;
}

void sched_dump_tasks(void) {
  printk("sched: ticks=%llu ctx_sw=%llu yields=%llu preempts=%llu\n",
         (unsigned long long)g_stats.ticks,
         (unsigned long long)g_stats.context_switches,
         (unsigned long long)g_stats.voluntary_yields,
         (unsigned long long)g_stats.preemptions);
  for (size_t i = 0; i < SCHED_MAX_TASKS; ++i) {
    task_t *t = &g_tasks[i];
    if (t->state != TASK_UNUSED) {
      printk("  task id=%llu state=%d prio=%u ts=%u vrun=%llu\n",
             (unsigned long long)t->id, (int)t->state, t->priority,
             t->timeslice, (unsigned long long)t->vruntime);
    }
  }
}

#if defined(__x86_64__)
__attribute__((naked)) void sched_arch_switch(task_t *prev, task_t *next) {
  __asm__ volatile(
      /* rdi = prev, rsi = next */
      "movq %%rbx, %c[o_rbx](%%rdi)\n"
      "movq %%rbp, %c[o_rbp](%%rdi)\n"
      "movq %%r12, %c[o_r12](%%rdi)\n"
      "movq %%r13, %c[o_r13](%%rdi)\n"
      "movq %%r14, %c[o_r14](%%rdi)\n"
      "movq %%r15, %c[o_r15](%%rdi)\n"
      "leaq 1f(%%rip), %%rax\n"
      "movq %%rax, %c[o_rip](%%rdi)\n"
      "movq %%rsp, %c[o_rsp](%%rdi)\n"
      "pushfq\n"
      "popq %%rax\n"
      "movq %%rax, %c[o_rflags](%%rdi)\n"

      /* Zmiana przestrzeni adresowej, jeśli next->cr3_or_satp != 0 */
      "movq %c[o_cr3](%%rsi), %%rax\n"
      "testq %%rax, %%rax\n"
      "jz 2f\n"
      "movq %%cr3, %%rdx\n"
      "cmpq %%rax, %%rdx\n"
      "je 2f\n"
      "movq %%rax, %%cr3\n"
      "2:\n"

      /* Odtworzenie kontekstu next */
      "movq %c[o_rbx](%%rsi), %%rbx\n"
      "movq %c[o_rbp](%%rsi), %%rbp\n"
      "movq %c[o_r12](%%rsi), %%r12\n"
      "movq %c[o_r13](%%rsi), %%r13\n"
      "movq %c[o_r14](%%rsi), %%r14\n"
      "movq %c[o_r15](%%rsi), %%r15\n"
      "movq %c[o_rsp](%%rsi), %%rsp\n"
      "movq %c[o_rip](%%rsi), %%rax\n"
      "jmp *%%rax\n"

      "1:\n"
      "ret\n"
      :
      : [o_rbx]    "i"(TASK_OFF_CTX + CTX_OFF_RBX),
        [o_rbp]    "i"(TASK_OFF_CTX + CTX_OFF_RBP),
        [o_r12]    "i"(TASK_OFF_CTX + CTX_OFF_R12),
        [o_r13]    "i"(TASK_OFF_CTX + CTX_OFF_R13),
        [o_r14]    "i"(TASK_OFF_CTX + CTX_OFF_R14),
        [o_r15]    "i"(TASK_OFF_CTX + CTX_OFF_R15),
        [o_rsp]    "i"(TASK_OFF_CTX + CTX_OFF_RSP),
        [o_rip]    "i"(TASK_OFF_CTX + CTX_OFF_RIP),
        [o_rflags] "i"(TASK_OFF_CTX + CTX_OFF_RFLAGS),
        [o_cr3]    "i"(TASK_OFF_ADDR_SPACE)
      : "memory");
}
#else
void sched_arch_switch(task_t *prev, task_t *next) {
  (void)prev;
  (void)next;
  for (;;) {
  }
}
#endif
