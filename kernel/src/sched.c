/*
 * Scheduler core: run queue bookkeeping, class selection, preemption
 * decisions and statistics. proc.c calls in here; the actual register and
 * address space switch stays in proc_schedule().
 */
#include "sched.h"
#include "arch.h"
#include "console.h"
#include "proc.h"
#include "rqq.h"
#include "smp.h"
#include "support.h"
#include "x86.h"

static struct rq g_rq;
static struct sched_stats g_stats;

static proc_t *proc_of(struct sched_entity *se) { return container_of(se, proc_t, se); }

uint64_t sched_clock(void) { return tsc_ns(); }

bool sched_need_resched(void) { return this_cpu()->need_resched; }
void sched_set_need_resched(void) { this_cpu()->need_resched = true; }
void sched_clear_need_resched(void) { this_cpu()->need_resched = false; }

static void resched_cpu(int cpu) {
  if (cpu >= 0) smp_resched((unsigned)cpu);
}

void sched_init(void) {
  rq_init(&g_rq);
  g_stats = (struct sched_stats){0};
  struct cpu *c = this_cpu();
  c->need_resched = false;
  c->sched_curr = NULL;
  c->idle_since = sched_clock();
}

static void set_weight(struct sched_entity *se) {
  se->weight = se->policy == SCHED_IDLE ? SCHED_IDLE_WEIGHT : fair_nice_to_weight(se->nice);
}

void sched_entity_init(struct sched_entity *se, const struct sched_entity *parent) {
  *se = (struct sched_entity){0};
  list_init(&se->node);
  se->policy = SCHED_NORMAL;
  if (parent != NULL) {
    /* Children inherit the policy, but never a real-time one: an RT parent
       spawning a busy child must not lock the machine up by accident. */
    se->policy = sched_policy_rt(parent->policy) ? SCHED_NORMAL : parent->policy;
    se->nice = parent->nice;
  }
  se->rr_left = SCHED_RR_SLICE_NS;
  se->cpu = -1;
  set_weight(se);
}

/* Would `woken` preempt what `c` is running now? */
static bool preempts(struct cpu *c, struct sched_entity *woken) {
  struct sched_entity *curr = &c->sched_curr->se;
  if (curr == woken) return false;
  if (sched_policy_rt(woken->policy)) {
    return !sched_policy_rt(curr->policy) || woken->rt_priority > curr->rt_priority;
  }
  if (sched_policy_rt(curr->policy)) return false;
  fair_update_curr(&g_rq, curr, sched_clock());
  return fair_wakeup_preempt(curr, woken);
}

/* Find a CPU for a newly runnable entity: an idle one first (this CPU
   preferred), otherwise one whose current task it should preempt. */
static void check_preempt(struct sched_entity *woken) {
  struct cpu *me = this_cpu();
  unsigned n = cpu_count();
  if (me->sched_curr == NULL && !me->need_resched) {
    me->need_resched = true;
    return;
  }
  for (unsigned i = 0; i < n; i++) {
    struct cpu *c = cpu_at(i);
    if (c != NULL && c->online && c->sched_curr == NULL && !c->need_resched) {
      smp_resched(i);
      return;
    }
  }
  if (me->sched_curr != NULL && preempts(me, woken)) {
    me->need_resched = true;
    return;
  }
  for (unsigned i = 0; i < n; i++) {
    struct cpu *c = cpu_at(i);
    if (c == NULL || c == me || !c->online || c->sched_curr == NULL || c->need_resched) continue;
    if (preempts(c, woken)) {
      smp_resched(i);
      return;
    }
  }
}

void sched_enqueue(proc_t *p, unsigned flags) {
  uint64_t irq = irq_save();
  struct sched_entity *se = &p->se;
  if (se->on_rq || se->cpu >= 0) {
    irq_restore(irq);
    return;
  }
  uint64_t now = sched_clock();
  if (!sched_policy_rt(se->policy)) {
    if (flags & ENQUEUE_NEW) {
      fair_place_entity(&g_rq, se, true);
    } else if (flags & ENQUEUE_WAKEUP) {
      fair_place_entity(&g_rq, se, false);
    }
  } else if (se->rr_left == 0) {
    se->rr_left = SCHED_RR_SLICE_NS;
  }
  se->wait_start = now;
  rq_enqueue(&g_rq, se, (flags & ENQUEUE_HEAD) != 0);
  if (flags & (ENQUEUE_WAKEUP | ENQUEUE_NEW)) check_preempt(se);
  irq_restore(irq);
}

void sched_dequeue(proc_t *p) {
  uint64_t irq = irq_save();
  rq_dequeue(&g_rq, &p->se);
  resched_cpu(p->se.cpu);
  irq_restore(irq);
}

static void put_prev(struct sched_entity *se, uint64_t now) {
  bool head = false;
  if (sched_policy_rt(se->policy)) {
    if (se->policy == SCHED_RR && se->rr_left == 0) {
      se->rr_left = SCHED_RR_SLICE_NS;
    } else {
      /* Preempted by a higher priority: keep the place in line. */
      head = !se->yielded;
    }
  } else if (se->yielded) {
    const struct sched_entity *last = rq_last_fair(&g_rq);
    if (last != NULL && last->vruntime > se->vruntime) se->vruntime = last->vruntime;
  }
  if (!se->yielded) se->nr_preempted++;
  se->yielded = false;
  se->wait_start = now;
  rq_enqueue(&g_rq, se, head);
}

proc_t *sched_pick_next(proc_t *prev, bool prev_runnable, bool prev_is_idle) {
  uint64_t irq = irq_save();
  struct cpu *me = this_cpu();
  uint64_t now = sched_clock();
  if (prev_is_idle) {
    me->idle_ns += now - me->idle_since;
  } else if (prev != NULL) {
    prev->se.cpu = -1;
    fair_update_curr(&g_rq, &prev->se, now);
    if (prev_runnable) {
      put_prev(&prev->se, now);
    } else {
      prev->se.nr_voluntary++;
      prev->se.yielded = false;
    }
  }

  struct sched_entity *se = rq_peek(&g_rq);
  if (se == NULL) {
    me->sched_curr = NULL;
    me->idle_since = now;
    irq_restore(irq);
    return NULL;
  }
  rq_dequeue(&g_rq, se);
  se->exec_start = now;
  se->prev_sum_exec = se->sum_exec;
  se->wait_sum += now - se->wait_start;
  se->nr_switches++;
  rq_update_min_vruntime(&g_rq, se);
  proc_t *next = proc_of(se);
  if (next != prev) g_stats.switches++;
  se->cpu = (int16_t)me->index;
  me->sched_curr = next;
  irq_restore(irq);
  return next;
}

void sched_tick(proc_t *curr, bool is_idle) {
  struct cpu *me = this_cpu();
  if (is_idle || curr == NULL) {
    if (g_rq.nr_running > 0) me->need_resched = true;
    return;
  }
  struct sched_entity *se = &curr->se;
  fair_update_curr(&g_rq, se, sched_clock());
  if (sched_policy_rt(se->policy)) {
    if (rq_top_rt_priority(&g_rq) > se->rt_priority) {
      me->need_resched = true;
    } else if (se->policy == SCHED_RR && se->rr_left == 0) {
      if (rq_top_rt_priority(&g_rq) == se->rt_priority) {
        me->need_resched = true;
        g_stats.preemptions++;
      } else {
        se->rr_left = SCHED_RR_SLICE_NS;
      }
    }
    return;
  }
  if (g_rq.nr_rt > 0) {
    me->need_resched = true;
  } else if (g_rq.nr_fair > 0 && fair_check_preempt_tick(&g_rq, se)) {
    me->need_resched = true;
    g_stats.preemptions++;
  }
}

void sched_yield_current(proc_t *curr) {
  if (curr != NULL) curr->se.yielded = true;
  g_stats.yields++;
  if (curr != NULL && curr->se.cpu >= 0) {
    resched_cpu(curr->se.cpu);
  } else {
    sched_set_need_resched();
  }
}

int sched_setscheduler(proc_t *p, int policy, int priority) {
  if (!sched_policy_valid(policy)) return -1;
  if (sched_policy_rt(policy) && (priority < SCHED_RT_PRIO_MIN || priority > SCHED_RT_PRIO_MAX)) return -1;
  if (!sched_policy_rt(policy) && (priority < NICE_MIN || priority > NICE_MAX)) return -1;
  uint64_t irq = irq_save();
  struct sched_entity *se = &p->se;
  bool queued = se->on_rq;
  if (queued) rq_dequeue(&g_rq, se);
  bool was_rt = sched_policy_rt(se->policy);
  se->policy = (uint8_t)policy;
  if (sched_policy_rt(policy)) {
    se->rt_priority = (uint8_t)priority;
    se->rr_left = SCHED_RR_SLICE_NS;
  } else {
    se->rt_priority = 0;
    se->nice = (int8_t)priority;
    if (was_rt && se->vruntime < g_rq.min_vruntime) se->vruntime = g_rq.min_vruntime;
  }
  set_weight(se);
  if (queued) {
    rq_enqueue(&g_rq, se, false);
    check_preempt(se);
  }
  resched_cpu(se->cpu);
  irq_restore(irq);
  return 0;
}

int sched_getparam(const proc_t *p, struct sched_param *out) {
  const struct sched_entity *se = &p->se;
  out->policy = se->policy;
  out->priority = sched_policy_rt(se->policy) ? se->rt_priority : se->nice;
  out->runtime_ns = se->sum_exec;
  out->vruntime_ns = se->vruntime;
  out->switches = se->nr_switches;
  out->wait_ns = se->wait_sum;
  return 0;
}

void sched_get_stats(struct sched_stats *out) {
  uint64_t irq = irq_save();
  *out = g_stats;
  uint64_t now = sched_clock();
  uint32_t running = 0;
  for (unsigned i = 0; i < cpu_count(); i++) {
    struct cpu *c = cpu_at(i);
    out->idle_ns += c->idle_ns;
    if (c->sched_curr == NULL) {
      out->idle_ns += now - c->idle_since;
    } else {
      running++;
    }
  }
  out->nr_running = g_rq.nr_running + running;
  out->nr_rt = g_rq.nr_rt;
  out->nr_fair = g_rq.nr_fair;
  irq_restore(irq);
}

static const char *policy_name(int policy) {
  switch (policy) {
  case SCHED_FIFO: return "fifo";
  case SCHED_RR: return "rr";
  case SCHED_BATCH: return "batch";
  case SCHED_IDLE: return "idle";
  default: return "normal";
  }
}

void sched_dump(void) {
  struct sched_stats st;
  sched_get_stats(&st);
  kprintf("[sched] running=%u rt=%u fair=%u switches=%lu preempt=%lu yields=%lu idle=%lu ms\n", st.nr_running,
          st.nr_rt, st.nr_fair, st.switches, st.preemptions, st.yields, st.idle_ns / 1000000ULL);
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *p = proc_at(i);
    if (p == NULL) continue;
    const struct sched_entity *se = &p->se;
    kprintf("  %-15s pid=%d %s prio=%d run=%lu ms vrun=%lu sw=%lu\n", p->name, p->pid, policy_name(se->policy),
            sched_policy_rt(se->policy) ? se->rt_priority : se->nice, se->sum_exec / 1000000ULL,
            se->vruntime / 1000000ULL, se->nr_switches);
  }
}
