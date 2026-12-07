#ifndef KOSIX_CPUIDLE_H
#define KOSIX_CPUIDLE_H

struct cpuidle_device {
	int cpu;
};

void cpuidle_pause_and_lock(void);
void cpuidle_resume_and_unlock(void);

#endif /* KOSIX_CPUIDLE_H */
