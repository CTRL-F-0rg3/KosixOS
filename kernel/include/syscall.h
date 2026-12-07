#ifndef KOSIX_SYSCALL_H
#define KOSIX_SYSCALL_H

#include "types.h"

long sys_sched_yield(void);
long sys_sched_setparam(int pid, int prio);

#endif /* KOSIX_SYSCALL_H */
