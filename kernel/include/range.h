#ifndef KOSIX_RANGE_H
#define KOSIX_RANGE_H

#include <stdbool.h>
#include <stdint.h>

struct range {
  uint64_t start;
  uint64_t end;
};

static inline uint64_t range_len(const struct range *r) { return r->end - r->start + 1; }
static inline bool range_contains(const struct range *r, uint64_t v) { return v >= r->start && v <= r->end; }

#endif
