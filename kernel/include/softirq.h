#ifndef KOSIX_SOFTIRQ_H
#define KOSIX_SOFTIRQ_H

enum {
	HI_SOFTIRQ = 0,
	TIMER_SOFTIRQ,
	NET_TX_SOFTIRQ,
	NET_RX_SOFTIRQ,
	SCHED_SOFTIRQ,
	NR_SOFTIRQS
};

void raise_softirq(unsigned int nr);
void open_softirq(int nr, void (*action)(void));

#endif /* KOSIX_SOFTIRQ_H */
