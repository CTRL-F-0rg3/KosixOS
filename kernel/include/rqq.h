#ifndef KOSIX_RQQ_H
#define KOSIX_RQQ_H

/*
 * Run queue: one per CPU (only the bootstrap CPU runs the scheduler today).
 * The running entity is never on the queue; it is put back by sched.c when
 * it is preempted or yields.
 */

#include "bitmap.h"
#include "list.h"
#include "sched.h"

struct rq {
  /* Real time: one FIFO list per priority, bit i set when list i is non-empty.
     Index 0 is the most important level (priority 99). */
  DECLARE_BITMAP(rt_bitmap, SCHED_RT_LEVELS);
  struct list_head rt_queue[SCHED_RT_LEVELS];
  /* Fair: sorted by vruntime, leftmost entity runs next. */
  struct list_head cfs;

  uint32_t nr_running;
  uint32_t nr_rt;
  uint32_t nr_fair;
  uint64_t fair_load;
  uint64_t min_vruntime;
};

void rq_init(struct rq *rq);
void rq_enqueue(struct rq *rq, struct sched_entity *se, bool head);
void rq_dequeue(struct rq *rq, struct sched_entity *se);
struct sched_entity *rq_peek(const struct rq *rq);
struct sched_entity *rq_first_fair(const struct rq *rq);
struct sched_entity *rq_last_fair(const struct rq *rq);
int rq_top_rt_priority(const struct rq *rq);
void rq_update_min_vruntime(struct rq *rq, const struct sched_entity *curr);

/* fair.c helpers that need the queue */
uint64_t fair_slice(const struct rq *rq, const struct sched_entity *se);
void fair_update_curr(struct rq *rq, struct sched_entity *curr, uint64_t now);
void fair_place_entity(struct rq *rq, struct sched_entity *se, bool initial);
bool fair_check_preempt_tick(const struct rq *rq, const struct sched_entity *curr);
bool fair_wakeup_preempt(const struct sched_entity *curr, const struct sched_entity *woken);

#endif
