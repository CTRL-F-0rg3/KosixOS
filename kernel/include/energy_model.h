#ifndef KOSIX_ENERGY_MODEL_H
#define KOSIX_ENERGY_MODEL_H

#include "types.h"

struct em_perf_state {
	unsigned long frequency;
	unsigned long power;
	unsigned long cost;
};

struct em_perf_domain {
	int nr_perf_states;
	struct em_perf_state *table;
};

struct em_perf_domain *em_cpu_get(int cpu);

#endif /* KOSIX_ENERGY_MODEL_H */
