#ifndef KOSIX_CACHEINFO_H
#define KOSIX_CACHEINFO_H

#include <stdint.h>

enum cache_type { CACHE_TYPE_NONE = 0, CACHE_TYPE_DATA = 1, CACHE_TYPE_INST = 2, CACHE_TYPE_UNIFIED = 3 };

struct cacheinfo {
  enum cache_type type;
  uint32_t level;
  uint32_t line_size;
  uint32_t ways;
  uint32_t sets;
  uint64_t size;
};

#endif
