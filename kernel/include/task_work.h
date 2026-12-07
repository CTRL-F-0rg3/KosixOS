#ifndef KOSIX_TASK_WORK_H
#define KOSIX_TASK_WORK_H

struct callback_head {
	struct callback_head *next;
	void (*func)(struct callback_head *);
};

struct task_struct;
int task_work_add(struct task_struct *task, struct callback_head *work, int notify);
void task_work_run(void);

#endif /* KOSIX_TASK_WORK_H */
