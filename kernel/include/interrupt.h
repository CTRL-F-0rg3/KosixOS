#ifndef KOSIX_INTERRUPT_H
#define KOSIX_INTERRUPT_H

int in_interrupt(void);
int in_serving_softirq(void);
void irq_enter(void);
void irq_exit(void);

#endif /* KOSIX_INTERRUPT_H */
