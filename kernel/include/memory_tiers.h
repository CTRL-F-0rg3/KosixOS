#ifndef KOSIX_MEMORY_TIERS_H
#define KOSIX_MEMORY_TIERS_H

enum memory_tier_id {
	MEMTIER_DRAM = 0,
	MEMTIER_PMEM,
	MEMTIER_HBM,
};

int numa_node_to_memtier(int node);

#endif /* KOSIX_MEMORY_TIERS_H */
