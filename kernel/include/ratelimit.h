#ifndef KOSIX_RATELIMIT_H
#define KOSIX_RATELIMIT_H

#include "types.h"

struct ratelimit_state {
	int interval_ms;
	int burst;
	int printed;
	int missed;
	u64 begin_ns;
};

int ___ratelimit(struct ratelimit_state *rs, const char *func);
#define printk_ratelimited(fmt, ...) do { } while (0)

#endif /* KOSIX_RATELIMIT_H */
