#ifndef KOSIX_KSYS_H
#define KOSIX_KSYS_H

#include "kerr.h"

#define K_RETRY ((kret_t)-1000)

void sys_init(uint64_t boot_unix_time);

#endif
