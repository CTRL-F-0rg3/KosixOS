#ifndef KOSIX_MUTEX_API_H
#define KOSIX_MUTEX_API_H

#include "mutex.h"

void sched_mutex_lock(struct mutex *m);
void sched_mutex_unlock(struct mutex *m);

#endif /* KOSIX_MUTEX_API_H */
