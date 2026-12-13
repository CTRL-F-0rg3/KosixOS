#ifndef KOSIX_POWER_H
#define KOSIX_POWER_H

#include <stdbool.h>
#include <stdint.h>

struct cpu;
struct trapframe;

enum power_profile { POWER_SAVER = 0, POWER_BALANCED = 1, POWER_PERFORMANCE = 2 };

enum power_flag {
  POWER_TICKLESS = 1u << 0,
  POWER_MWAIT = 1u << 1,
  POWER_HWP = 1u << 2,
  POWER_EPB = 1u << 3,
  POWER_EIST = 1u << 4,
  POWER_RAPL = 1u << 5,
  POWER_TEMP = 1u << 6,
  POWER_ARAT = 1u << 7,
  POWER_INVARIANT_TSC = 1u << 8,
  POWER_DEEP_IDLE = 1u << 9,
  POWER_HYPERVISOR = 1u << 10,
};

/* Layout shared with userspace (rt::dev::PowerInfo). */
struct power_info {
  uint32_t profile;
  uint32_t flags;
  uint32_t idle_hint;
  uint32_t cpus;
  uint32_t mhz;
  uint32_t min_mhz;
  uint32_t base_mhz;
  uint32_t max_mhz;
  int32_t temp_c;
  uint32_t reserved;
  uint64_t energy_uj;
  uint64_t timer_irqs;
  uint64_t idle_ns;
  uint64_t uptime_ns;
};

/* One process in the POWER_OP_WAKERS list. */
struct power_waker {
  uint32_t pid;
  uint32_t reserved;
  uint64_t wakeups;
  char name[16];
};

void power_init(void);
/* Recovers from a #GP raised by a probed model specific register. */
bool power_msr_fault(struct trapframe *tf);
/* Applies the current profile on this CPU when it changed. */
void power_cpu_update(struct cpu *c);
/* Sleeps until an interrupt (or a write to c->need_resched). Interrupts must
   be disabled; `keep_timer` asks for a state the local APIC timer survives. */
void power_idle(struct cpu *c, bool keep_timer);
/* The periodic tick may stop while idle: invariant TSC and local APIC. */
bool power_tickless(void);
/* Called from the time keeping CPU's timer interrupt. */
void power_tick(void);

int power_set_profile(uint32_t profile);
int power_set_deep_idle(bool on);
void power_get_info(struct power_info *out);

#endif
