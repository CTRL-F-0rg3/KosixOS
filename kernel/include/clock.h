#ifndef KOSIX_CLOCK_H
#define KOSIX_CLOCK_H

#include "types.h"

u64 sched_clock_cpu(int cpu);
u64 ktime_get_ns(void);

#endif /* KOSIX_CLOCK_H */
