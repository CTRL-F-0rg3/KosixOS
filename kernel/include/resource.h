#ifndef KOSIX_RESOURCE_H
#define KOSIX_RESOURCE_H

#include <stdint.h>

#define IORESOURCE_IO 0x100U
#define IORESOURCE_MEM 0x200U
#define IORESOURCE_IRQ 0x400U

struct resource {
  uint64_t start;
  uint64_t end;
  const char *name;
  unsigned flags;
};

#endif
