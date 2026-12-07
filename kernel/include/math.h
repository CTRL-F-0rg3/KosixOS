#ifndef KOSIX_MATH_H
#define KOSIX_MATH_H

#include "types.h"

static inline u64 min_u64(u64 a, u64 b) { return a < b ? a : b; }
static inline u64 max_u64(u64 a, u64 b) { return a > b ? a : b; }
static inline u64 clamp_u64(u64 val, u64 lo, u64 hi) {
	return val < lo ? lo : (val > hi ? hi : val);
}

#endif /* KOSIX_MATH_H */
