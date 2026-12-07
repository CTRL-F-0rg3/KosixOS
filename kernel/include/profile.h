#ifndef KOSIX_PROFILE_H
#define KOSIX_PROFILE_H

struct task_struct;
void profile_hits(int type, void *ip, unsigned int num_hits);
void profile_task_exit(struct task_struct *task);

#endif /* KOSIX_PROFILE_H */
