#ifndef KOSIX_SWITCH_TO_H
#define KOSIX_SWITCH_TO_H

struct task_struct;
struct task_struct *__switch_to(struct task_struct *prev, struct task_struct *next);

#endif /* KOSIX_SWITCH_TO_H */
