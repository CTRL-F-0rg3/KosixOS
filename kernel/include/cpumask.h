#ifndef KOSIX_CPUMASK_H
#define KOSIX_CPUMASK_H

#include "types.h"

#define NR_CPUS 64

typedef struct cpumask {
	unsigned long bits[(NR_CPUS + 63) / 64];
} cpumask_t;

static inline void cpumask_clear(cpumask_t *dst) {
	for (int i = 0; i < (int)(sizeof(dst->bits) / sizeof(dst->bits[0])); i++)
		dst->bits[i] = 0;
}

static inline void cpumask_set_cpu(unsigned int cpu, cpumask_t *dst) {
	if (cpu < NR_CPUS)
		dst->bits[cpu / 64] |= (1UL << (cpu % 64));
}

static inline int cpumask_test_cpu(unsigned int cpu, const cpumask_t *src) {
	if (cpu >= NR_CPUS)
		return 0;
	return !!(src->bits[cpu / 64] & (1UL << (cpu % 64)));
}

#endif /* KOSIX_CPUMASK_H */
