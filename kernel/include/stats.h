#ifndef KOSIX_STATS_H
#define KOSIX_STATS_H

#include "types.h"

struct sched_statistics {
	u64 wait_start;
	u64 wait_max;
	u64 wait_sum;
	u64 exec_max;
};

#endif /* KOSIX_STATS_H */
