#ifndef KOSIX_ISOLATION_H
#define KOSIX_ISOLATION_H

#include "cpumask.h"

enum hk_type {
	HK_TYPE_TIMER = 0,
	HK_TYPE_RCU,
	HK_TYPE_MISC,
	HK_TYPE_SCHED,
};

bool housekeeping_cpu(int cpu, enum hk_type type);
const cpumask_t *housekeeping_cpumask(enum hk_type type);

#endif /* KOSIX_ISOLATION_H */
