#ifndef KOSIX_CPUTIME_H
#define KOSIX_CPUTIME_H

#include "types.h"

struct sched_entity;
void account_group_exec_runtime(struct sched_entity *se, u64 delta_exec);

#endif /* KOSIX_CPUTIME_H */
