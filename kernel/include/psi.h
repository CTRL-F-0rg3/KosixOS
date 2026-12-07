#ifndef KOSIX_PSI_H
#define KOSIX_PSI_H

struct rq;
struct task_struct;

void psi_task_change(struct task_struct *task, int clear, int set);
void psi_sched_switch(struct task_struct *prev, struct task_struct *next, bool sleep);

#endif /* KOSIX_PSI_H */
