#ifndef KOSIX_SCHED_H
#define KOSIX_SCHED_H

/*
 * KosixOS scheduler.
 *
 * Two classes share one run queue (see rqq.h):
 *   - real time: SCHED_FIFO and SCHED_RR, priorities 1..99, always run first;
 *     FIFO runs until it blocks or yields, RR rotates every SCHED_RR_SLICE_NS;
 *   - fair:      SCHED_NORMAL, SCHED_BATCH and SCHED_IDLE, ordered by virtual
 *     runtime weighted by nice (-20..19), CFS style (see fair.c).
 * BATCH never preempts on wake-up, IDLE runs with the smallest weight.
 *
 * The scheduler only orders processes; proc.c owns their state, address
 * space and trap frames and calls in here on block, wake-up, tick and switch.
 */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "list.h"

struct proc;

enum sched_policy {
  SCHED_NORMAL = 0,
  SCHED_FIFO = 1,
  SCHED_RR = 2,
  SCHED_BATCH = 3,
  SCHED_IDLE = 5,
};

#define SCHED_RT_PRIO_MIN 1
#define SCHED_RT_PRIO_MAX 99
#define SCHED_RT_LEVELS 100

#define NICE_MIN (-20)
#define NICE_MAX 19
#define NICE_0_LOAD 1024U
#define SCHED_IDLE_WEIGHT 3U

/* Tunables, all in nanoseconds. */
#define SCHED_LATENCY_NS 6000000ULL
#define SCHED_MIN_GRANULARITY_NS 750000ULL
#define SCHED_WAKEUP_GRANULARITY_NS 1000000ULL
#define SCHED_RR_SLICE_NS 100000000ULL

/* Flags for sched_enqueue(). */
#define ENQUEUE_WAKEUP (1U << 0)
#define ENQUEUE_NEW (1U << 1)
#define ENQUEUE_HEAD (1U << 2)

struct sched_entity {
  struct list_head node;
  uint8_t policy;
  uint8_t rt_priority;
  int8_t nice;
  bool on_rq;
  bool yielded;
  int16_t cpu; /* CPU running this entity, -1 when it is not running */
  uint32_t weight;

  uint64_t vruntime;
  uint64_t exec_start;
  uint64_t sum_exec;
  uint64_t prev_sum_exec; /* sum_exec when last picked */
  uint64_t rr_left;
  uint64_t wait_start;

  uint64_t nr_switches;
  uint64_t nr_voluntary;
  uint64_t nr_preempted;
  uint64_t wait_sum;
};

struct sched_param {
  int32_t policy;
  int32_t priority; /* RT: 1..99, fair: nice -20..19 */
  uint64_t runtime_ns;
  uint64_t vruntime_ns;
  uint64_t switches;
  uint64_t wait_ns;
};

struct sched_stats {
  uint64_t switches;
  uint64_t preemptions;
  uint64_t yields;
  uint64_t idle_ns;
  uint32_t nr_running;
  uint32_t nr_rt;
  uint32_t nr_fair;
};

void sched_init(void);
uint64_t sched_clock(void);

void sched_entity_init(struct sched_entity *se, const struct sched_entity *parent);
void sched_enqueue(struct proc *p, unsigned flags);
void sched_dequeue(struct proc *p);
struct proc *sched_pick_next(struct proc *prev, bool prev_runnable, bool prev_is_idle);
void sched_tick(struct proc *curr, bool is_idle);
void sched_yield_current(struct proc *curr);

bool sched_need_resched(void);
void sched_set_need_resched(void);
void sched_clear_need_resched(void);

int sched_setscheduler(struct proc *p, int policy, int priority);
int sched_getparam(const struct proc *p, struct sched_param *out);
void sched_get_stats(struct sched_stats *out);
void sched_dump(void);

static inline bool sched_policy_rt(int policy) { return policy == SCHED_FIFO || policy == SCHED_RR; }
static inline bool sched_policy_valid(int policy) {
  return policy == SCHED_NORMAL || policy == SCHED_FIFO || policy == SCHED_RR || policy == SCHED_BATCH ||
         policy == SCHED_IDLE;
}

/* fair.c */
uint32_t fair_nice_to_weight(int nice);
uint64_t fair_calc_delta(uint64_t delta_ns, uint32_t weight);

#endif
