#ifndef KOSIX_TOPOLOGY_H
#define KOSIX_TOPOLOGY_H

#include "cpumask.h"

int topology_physical_package_id(int cpu);
const cpumask_t *topology_core_cpumask(int cpu);
const cpumask_t *cpu_coregroup_mask(int cpu);

#endif /* KOSIX_TOPOLOGY_H */
