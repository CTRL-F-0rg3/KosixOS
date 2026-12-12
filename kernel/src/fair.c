/*
 * Fair scheduling class (SCHED_NORMAL / SCHED_BATCH / SCHED_IDLE).
 *
 * Every entity accumulates virtual runtime: real runtime scaled by
 * NICE_0_LOAD / weight, so a task with twice the weight advances half as
 * fast and gets twice the CPU. The entity with the smallest vruntime runs.
 * Each nice step changes the weight by ~25%, which is ~10% CPU between two
 * competing tasks.
 */
#include "rqq.h"
#include "sched.h"

static const uint32_t g_nice_weight[40] = {
    /* -20 */ 88761, 71755, 56483, 46273, 36291,
    /* -15 */ 29154, 23254, 18705, 14949, 11916,
    /* -10 */ 9548,  7620,  6100,  4904,  3906,
    /*  -5 */ 3121,  2501,  1991,  1586,  1277,
    /*   0 */ 1024,  820,   655,   526,   423,
    /*   5 */ 335,   272,   215,   172,   137,
    /*  10 */ 110,   87,    70,    56,    45,
    /*  15 */ 36,    29,    23,    18,    15,
};

uint32_t fair_nice_to_weight(int nice) {
  if (nice < NICE_MIN) nice = NICE_MIN;
  if (nice > NICE_MAX) nice = NICE_MAX;
  return g_nice_weight[nice - NICE_MIN];
}

uint64_t fair_calc_delta(uint64_t delta_ns, uint32_t weight) {
  if (weight == NICE_0_LOAD || weight == 0) return delta_ns;
  /* delta * 1024 fits in 64 bits for any realistic delta (< 500 years). */
  return delta_ns * NICE_0_LOAD / weight;
}

/* Length of the scheduling period: every runnable entity should run once
   within it, but no slice may drop under the minimum granularity. */
static uint64_t sched_period(uint32_t nr_running) {
  uint64_t nr_latency = SCHED_LATENCY_NS / SCHED_MIN_GRANULARITY_NS;
  if (nr_running > nr_latency) return nr_running * SCHED_MIN_GRANULARITY_NS;
  return SCHED_LATENCY_NS;
}

uint64_t fair_slice(const struct rq *rq, const struct sched_entity *se) {
  uint32_t nr = rq->nr_fair + (se->on_rq ? 0U : 1U);
  uint64_t load = rq->fair_load + (se->on_rq ? 0U : se->weight);
  if (load == 0) load = se->weight ? se->weight : NICE_0_LOAD;
  uint64_t slice = sched_period(nr) * se->weight / load;
  return slice < SCHED_MIN_GRANULARITY_NS ? SCHED_MIN_GRANULARITY_NS : slice;
}

void fair_update_curr(struct rq *rq, struct sched_entity *curr, uint64_t now) {
  if (curr->exec_start == 0 || now <= curr->exec_start) {
    curr->exec_start = now;
    return;
  }
  uint64_t delta = now - curr->exec_start;
  curr->exec_start = now;
  curr->sum_exec += delta;
  if (sched_policy_rt(curr->policy)) {
    curr->rr_left = curr->rr_left > delta ? curr->rr_left - delta : 0;
    return;
  }
  curr->vruntime += fair_calc_delta(delta, curr->weight);
  rq_update_min_vruntime(rq, curr);
}

/* New entities start one slice behind everybody (so fork bombs cannot starve
   the system); sleepers get at most half a latency period of credit. */
void fair_place_entity(struct rq *rq, struct sched_entity *se, bool initial) {
  uint64_t v = rq->min_vruntime;
  if (initial) {
    v += fair_calc_delta(fair_slice(rq, se), se->weight);
  } else {
    uint64_t credit = SCHED_LATENCY_NS / 2;
    v = v > credit ? v - credit : 0;
  }
  if (initial || v > se->vruntime) se->vruntime = v;
}

bool fair_check_preempt_tick(const struct rq *rq, const struct sched_entity *curr) {
  uint64_t ran = curr->sum_exec - curr->prev_sum_exec;
  if (ran >= fair_slice(rq, curr)) return true;
  if (ran < SCHED_MIN_GRANULARITY_NS) return false;
  const struct sched_entity *first = rq_first_fair(rq);
  if (first == NULL || first->vruntime >= curr->vruntime) return false;
  return curr->vruntime - first->vruntime > fair_slice(rq, curr);
}

bool fair_wakeup_preempt(const struct sched_entity *curr, const struct sched_entity *woken) {
  if (woken->policy == SCHED_BATCH || woken->policy == SCHED_IDLE) return false;
  if (curr->policy == SCHED_IDLE) return true;
  uint64_t gran = fair_calc_delta(SCHED_WAKEUP_GRANULARITY_NS, woken->weight);
  return woken->vruntime + gran < curr->vruntime;
}
