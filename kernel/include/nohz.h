#ifndef KOSIX_NOHZ_H
#define KOSIX_NOHZ_H

struct rq;
void nohz_balance_enter_idle(int cpu);
void trigger_nohz_balancer(struct rq *rq);

#endif /* KOSIX_NOHZ_H */
