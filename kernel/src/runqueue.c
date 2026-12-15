/*
 * Run queue primitives: real-time priority lists and the vruntime ordered
 * fair list. Callers (sched.c) hold interrupts off.
 */
#include "rqq.h"
#include "support.h"

static unsigned rt_index(const struct sched_entity *se) {
  unsigned prio = se->rt_priority;
  if (prio < SCHED_RT_PRIO_MIN) prio = SCHED_RT_PRIO_MIN;
  if (prio > SCHED_RT_PRIO_MAX) prio = SCHED_RT_PRIO_MAX;
  return SCHED_RT_PRIO_MAX - prio;
}

static struct sched_entity *entity(struct list_head *node) {
  return list_entry(node, struct sched_entity, node);
}

void rq_init(struct rq *rq) {
  bitmap_zero(rq->rt_bitmap, SCHED_RT_LEVELS);
  for (unsigned i = 0; i < SCHED_RT_LEVELS; i++) list_init(&rq->rt_queue[i]);
  list_init(&rq->cfs);
  rq->nr_running = 0;
  rq->nr_rt = 0;
  rq->nr_fair = 0;
  rq->fair_load = 0;
  rq->min_vruntime = 0;
}

static void fair_insert(struct rq *rq, struct sched_entity *se) {
  struct list_head *pos;
  /* Equal vruntime goes behind existing entities: FIFO among equals. */
  list_for_each(pos, &rq->cfs) {
    if (entity(pos)->vruntime > se->vruntime) {
      list_insert_between(&se->node, pos->prev, pos);
      return;
    }
  }
  list_add_tail(&se->node, &rq->cfs);
}

void rq_enqueue(struct rq *rq, struct sched_entity *se, bool head) {
  if (se->on_rq) return;
  if (sched_policy_rt(se->policy)) {
    unsigned idx = rt_index(se);
    if (head) {
      list_add(&se->node, &rq->rt_queue[idx]);
    } else {
      list_add_tail(&se->node, &rq->rt_queue[idx]);
    }
    set_bit(idx, rq->rt_bitmap);
    rq->nr_rt++;
  } else {
    fair_insert(rq, se);
    rq->nr_fair++;
    rq->fair_load += se->weight;
  }
  se->on_rq = true;
  rq->nr_running++;
}

void rq_dequeue(struct rq *rq, struct sched_entity *se) {
  if (!se->on_rq) return;
  list_del(&se->node);
  if (sched_policy_rt(se->policy)) {
    unsigned idx = rt_index(se);
    if (list_empty(&rq->rt_queue[idx])) clear_bit(idx, rq->rt_bitmap);
    rq->nr_rt--;
  } else {
    rq->nr_fair--;
    rq->fair_load -= se->weight;
  }
  se->on_rq = false;
  rq->nr_running--;
}

struct sched_entity *rq_first_fair(const struct rq *rq) {
  return list_empty(&rq->cfs) ? NULL : entity(rq->cfs.next);
}

struct sched_entity *rq_last_fair(const struct rq *rq) {
  return list_empty(&rq->cfs) ? NULL : entity(rq->cfs.prev);
}

int rq_top_rt_priority(const struct rq *rq) {
  unsigned idx = bitmap_find_first(rq->rt_bitmap, SCHED_RT_LEVELS);
  return idx >= SCHED_RT_LEVELS ? 0 : (int)(SCHED_RT_PRIO_MAX - idx);
}

struct sched_entity *rq_peek(const struct rq *rq) {
  unsigned idx = bitmap_find_first(rq->rt_bitmap, SCHED_RT_LEVELS);
  if (idx < SCHED_RT_LEVELS) return entity(rq->rt_queue[idx].next);
  return rq_first_fair(rq);
}

/* min_vruntime only moves forward; it tracks the smallest vruntime among the
   queued entities and the running one, so new or woken entities are placed
   relative to the present instead of the distant past. */
void rq_update_min_vruntime(struct rq *rq, const struct sched_entity *curr) {
  uint64_t v = rq->min_vruntime;
  bool have = false;
  if (curr != NULL && !sched_policy_rt(curr->policy)) {
    v = curr->vruntime;
    have = true;
  }
  const struct sched_entity *first = rq_first_fair(rq);
  if (first != NULL) {
    v = have ? (first->vruntime < v ? first->vruntime : v) : first->vruntime;
    have = true;
  }
  if (have && v > rq->min_vruntime) rq->min_vruntime = v;
}
