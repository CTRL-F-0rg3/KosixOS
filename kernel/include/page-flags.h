#ifndef KOSIX_PAGE_FLAGS_H
#define KOSIX_PAGE_FLAGS_H

enum pageflags {
  PG_locked = 0,
  PG_dirty,
  PG_reserved,
  PG_owned,
  PG_mmio,
};

#endif
