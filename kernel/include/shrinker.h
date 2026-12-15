#ifndef KOSIX_SHRINKER_H
#define KOSIX_SHRINKER_H

struct shrinker {
  unsigned long (*count)(struct shrinker *s);
  unsigned long (*scan)(struct shrinker *s, unsigned long nr);
};

#endif
