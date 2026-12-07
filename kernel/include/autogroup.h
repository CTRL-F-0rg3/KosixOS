#ifndef KOSIX_AUTOGROUP_H
#define KOSIX_AUTOGROUP_H

struct task_struct;
struct autogroup {
	int id;
};

void sched_autogroup_create_attach(struct task_struct *p);
void sched_autogroup_detach(struct task_struct *p);

#endif /* KOSIX_AUTOGROUP_H */
