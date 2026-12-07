#ifndef KOSIX_PRIO_H
#define KOSIX_PRIO_H

#define MAX_PRIO        140
#define MAX_RT_PRIO     100
#define NICE_WIDTH      20
#define DEFAULT_PRIO    (MAX_RT_PRIO + NICE_WIDTH)
#define PRIO_TO_NICE(p) ((p) - DEFAULT_PRIO)
#define NICE_TO_PRIO(n) ((n) + DEFAULT_PRIO)

#endif /* KOSIX_PRIO_H */
