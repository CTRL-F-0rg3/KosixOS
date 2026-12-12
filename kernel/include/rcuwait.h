#ifndef KOSIX_RCUWAIT_H
#define KOSIX_RCUWAIT_H

struct proc;

struct rcuwait {
  struct proc *task;
};

#define __RCUWAIT_INITIALIZER(name) {.task = 0}

#endif
