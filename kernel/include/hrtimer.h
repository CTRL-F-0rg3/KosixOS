#ifndef KOSIX_HRTIMER_H
#define KOSIX_HRTIMER_H

#include "types.h"

enum hrtimer_restart {
	HRTIMER_NORESTART = 0,
	HRTIMER_RESTART   = 1,
};

struct hrtimer {
	u64 expires_ns;
	enum hrtimer_restart (*function)(struct hrtimer *);
};

void hrtimer_init(struct hrtimer *timer, u64 (*cb)(void));
int hrtimer_cancel(struct hrtimer *timer);

#endif /* KOSIX_HRTIMER_H */
