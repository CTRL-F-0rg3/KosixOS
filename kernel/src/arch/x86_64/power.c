/*
 * CPU power management.
 *
 * Idle: MWAIT into the deepest C-state CPUID leaf 5 lists, HLT where MWAIT
 * is missing. A CPU whose local APIC timer must keep running (the one that
 * keeps time) stays in C1 unless the timer is always running (ARAT).
 *
 * Profiles: Intel HWP (energy/performance preference and the allowed
 * performance range), else the energy/performance bias and a fixed P-state.
 *
 * Statistics: package energy (RAPL), package temperature, current ratio.
 */
#include "power.h"
#include "arch.h"
#include "console.h"
#include "proc.h"
#include "sched.h"
#include "smp.h"
#include "x86.h"

#define MSR_PLATFORM_INFO 0xCE
#define MSR_PERF_STATUS 0x198
#define MSR_PERF_CTL 0x199
#define MSR_MISC_ENABLE 0x1A0
#define MSR_TEMPERATURE_TARGET 0x1A2
#define MSR_TURBO_RATIO_LIMIT 0x1AD
#define MSR_ENERGY_PERF_BIAS 0x1B0
#define MSR_PACKAGE_THERM_STATUS 0x1B1
#define MSR_RAPL_POWER_UNIT 0x606
#define MSR_PKG_ENERGY_STATUS 0x611
#define MSR_PM_ENABLE 0x770
#define MSR_HWP_CAPABILITIES 0x771
#define MSR_HWP_REQUEST 0x774

#define BUS_MHZ 100U

static struct {
  uint32_t flags;
  uint32_t deep_hint;
  bool intel_msrs;
  uint8_t lowest, efficient, guaranteed, highest;
  uint32_t energy_shift;
  uint32_t energy_last;
  uint64_t energy_raw;
  uint32_t tjmax;
} g;

/* Model specific registers differ between CPU models: a missing one raises
   #GP, which the trap handler turns into a failed read or write here. */
static volatile bool g_msr_faulted[SMP_MAX_CPUS];

__attribute__((noinline)) static bool msr_read(uint32_t reg, uint64_t *out) {
  uint32_t lo = 0, hi = 0;
  g_msr_faulted[cpu_index()] = false;
  __asm__ volatile(".globl power_rdmsr_insn\npower_rdmsr_insn: rdmsr" : "=a"(lo), "=d"(hi) : "c"(reg) : "memory");
  *out = ((uint64_t)hi << 32) | lo;
  return !g_msr_faulted[cpu_index()];
}

__attribute__((noinline)) static bool msr_write(uint32_t reg, uint64_t v) {
  g_msr_faulted[cpu_index()] = false;
  __asm__ volatile(".globl power_wrmsr_insn\npower_wrmsr_insn: wrmsr"
                   :
                   : "c"(reg), "a"((uint32_t)v), "d"((uint32_t)(v >> 32))
                   : "memory");
  return !g_msr_faulted[cpu_index()];
}

bool power_msr_fault(struct trapframe *tf) {
  extern char power_rdmsr_insn[], power_wrmsr_insn[];
  if (tf->vec != 13 || (tf->rip != (uint64_t)power_rdmsr_insn && tf->rip != (uint64_t)power_wrmsr_insn)) return false;
  g_msr_faulted[cpu_index()] = true;
  tf->rip += 2;
  return true;
}

static uint64_t msr(uint32_t reg) {
  uint64_t v = 0;
  return msr_read(reg, &v) ? v : 0;
}

static volatile uint32_t g_profile = POWER_BALANCED;
static volatile uint32_t g_generation = 1;

static void cpuid(uint32_t leaf, uint32_t sub, uint32_t r[4]) {
  __asm__ volatile("cpuid" : "=a"(r[0]), "=b"(r[1]), "=c"(r[2]), "=d"(r[3]) : "a"(leaf), "c"(sub));
}

static uint8_t field(uint64_t v, unsigned shift) { return (uint8_t)(v >> shift); }

static void detect_mwait(const uint32_t leaf1[4], uint32_t max_leaf, bool intel) {
  if (!(leaf1[2] & (1U << 3)) || max_leaf < 5) return;
  uint32_t r[4];
  cpuid(5, 0, r);
  /* Waking on interrupts while IF=0 keeps the idle loop free of races. */
  if (!(r[2] & 1U) || !(r[2] & 2U)) return;
  g.flags |= POWER_MWAIT | POWER_DEEP_IDLE;
  if (!intel) return;
  for (unsigned n = 7; n >= 1; n--) {
    uint32_t substates = (r[3] >> (n * 4)) & 0xF;
    if (substates != 0) {
      g.deep_hint = ((n - 1) << 4) | (substates - 1);
      break;
    }
  }
}

static void detect_limits(void) {
  if (g.flags & POWER_HWP) {
    uint64_t caps = msr(MSR_HWP_CAPABILITIES);
    g.highest = field(caps, 0);
    g.guaranteed = field(caps, 8);
    g.efficient = field(caps, 16);
    g.lowest = field(caps, 24);
  } else if (g.intel_msrs) {
    uint64_t info = msr(MSR_PLATFORM_INFO);
    g.guaranteed = field(info, 8);
    g.efficient = field(info, 40);
    g.lowest = g.efficient;
    g.highest = field(msr(MSR_TURBO_RATIO_LIMIT), 0);
    if (g.highest < g.guaranteed) g.highest = g.guaranteed;
  }
}

void power_init(void) {
  uint32_t r[4], leaf1[4];
  cpuid(0, 0, r);
  uint32_t max_leaf = r[0];
  bool intel = r[1] == 0x756E6547U && r[3] == 0x49656E69U && r[2] == 0x6C65746EU;
  cpuid(1, 0, leaf1);
  if (leaf1[2] & (1U << 31)) g.flags |= POWER_HYPERVISOR;

  cpuid(0x80000000U, 0, r);
  if (r[0] >= 0x80000007U) {
    cpuid(0x80000007U, 0, r);
    if (r[3] & (1U << 8)) g.flags |= POWER_INVARIANT_TSC;
  }

  detect_mwait(leaf1, max_leaf, intel);

  uint32_t family = (leaf1[0] >> 8) & 0xF;
  uint32_t model = ((leaf1[0] >> 4) & 0xF) | ((leaf1[0] >> 12) & 0xF0);
  /* Sandy Bridge and newer have every model specific register used here. */
  g.intel_msrs = intel && family == 6 && model >= 0x2A && !(g.flags & POWER_HYPERVISOR);

  if (max_leaf >= 6) {
    cpuid(6, 0, r);
    if (r[0] & (1U << 2)) g.flags |= POWER_ARAT;
    if (r[0] & (1U << 7)) g.flags |= POWER_HWP;
    if (r[2] & (1U << 3)) g.flags |= POWER_EPB;
    if (g.intel_msrs && (r[0] & (1U << 6))) g.flags |= POWER_TEMP;
  }
  if (g.intel_msrs && (leaf1[2] & (1U << 7)) && (msr(MSR_MISC_ENABLE) & (1ULL << 16))) g.flags |= POWER_EIST;

  if ((g.flags & POWER_HWP) && !msr_write(MSR_PM_ENABLE, 1)) g.flags &= ~POWER_HWP;
  detect_limits();

  uint64_t unit, energy;
  if (g.intel_msrs && msr_read(MSR_RAPL_POWER_UNIT, &unit) && msr_read(MSR_PKG_ENERGY_STATUS, &energy)) {
    g.flags |= POWER_RAPL;
    g.energy_shift = (uint32_t)(unit >> 8) & 0x1F;
    g.energy_last = (uint32_t)energy;
  }
  if (g.flags & POWER_TEMP) {
    g.tjmax = field(msr(MSR_TEMPERATURE_TARGET), 16);
    if (g.tjmax == 0) g.tjmax = 100;
  }
  if (power_tickless()) g.flags |= POWER_TICKLESS;

  kprintf("[power] idle=%s hint=%x hwp=%u epb=%u eist=%u arat=%u invtsc=%u ratio %u-%u-%u tickless=%u\n",
          (g.flags & POWER_MWAIT) ? "mwait" : "hlt", g.deep_hint, !!(g.flags & POWER_HWP), !!(g.flags & POWER_EPB),
          !!(g.flags & POWER_EIST), !!(g.flags & POWER_ARAT), !!(g.flags & POWER_INVARIANT_TSC), g.lowest,
          g.guaranteed, g.highest, !!(g.flags & POWER_TICKLESS));
}

bool power_tickless(void) {
  /* A hypervisor keeps the TSC running across HLT even without the flag. */
  bool steady_tsc = g.flags & (POWER_INVARIANT_TSC | POWER_HYPERVISOR);
  return apic_active() && tsc_hz() != 0 && steady_tsc;
}

static void apply_hwp(uint32_t profile) {
  uint8_t min = g.lowest, max = g.highest, epp = 0x80, epb = 6;
  if (profile == POWER_SAVER) {
    max = g.guaranteed;
    epp = 0xFF;
    epb = 15;
  } else if (profile == POWER_PERFORMANCE) {
    min = g.guaranteed;
    epp = 0;
    epb = 0;
  }
  uint64_t request = (uint64_t)min | ((uint64_t)max << 8) | ((uint64_t)epp << 24);
  msr_write(MSR_PM_ENABLE, 1);
  msr_write(MSR_HWP_REQUEST, request);
  if (g.flags & POWER_EPB) msr_write(MSR_ENERGY_PERF_BIAS, epb);
}

static void apply_legacy(uint32_t profile) {
  if (g.flags & POWER_EPB) {
    uint64_t epb = profile == POWER_SAVER ? 15 : profile == POWER_PERFORMANCE ? 0 : 6;
    msr_write(MSR_ENERGY_PERF_BIAS, epb);
  }
  if (!(g.flags & POWER_EIST) || g.guaranteed == 0) return;
  uint8_t ratio = profile == POWER_SAVER ? g.efficient : profile == POWER_PERFORMANCE ? g.highest : g.guaranteed;
  msr_write(MSR_PERF_CTL, (uint64_t)ratio << 8);
}

void power_cpu_update(struct cpu *c) {
  uint32_t generation = g_generation;
  if (c->power_generation == generation) return;
  c->power_generation = generation;
  if (g.flags & POWER_HWP) {
    apply_hwp(g_profile);
  } else {
    apply_legacy(g_profile);
  }
}

void power_idle(struct cpu *c, bool keep_timer) {
  if (!(g.flags & POWER_MWAIT)) {
    __asm__ volatile("sti; hlt; cli" ::: "memory");
    return;
  }
  uint32_t hint = 0;
  if ((g.flags & POWER_DEEP_IDLE) && (!keep_timer || (g.flags & POWER_ARAT))) hint = g.deep_hint;
  __asm__ volatile("monitor" : : "a"(&c->need_resched), "c"(0), "d"(0) : "memory");
  if (!c->need_resched) __asm__ volatile("mwait" : : "a"(hint), "c"(1) : "memory");
  __asm__ volatile("sti; nop; cli" ::: "memory");
}

int power_set_profile(uint32_t profile) {
  if (profile > POWER_PERFORMANCE) return -1;
  g_profile = profile;
  __atomic_add_fetch(&g_generation, 1, __ATOMIC_SEQ_CST);
  power_cpu_update(this_cpu());
  for (unsigned i = 0; i < cpu_count(); i++) smp_resched(i);
  return 0;
}

int power_set_deep_idle(bool on) {
  if (!(g.flags & POWER_MWAIT)) return -1;
  if (on) {
    g.flags |= POWER_DEEP_IDLE;
  } else {
    g.flags &= ~POWER_DEEP_IDLE;
  }
  return 0;
}

static uint64_t energy_uj(void) {
  uint32_t now = (uint32_t)msr(MSR_PKG_ENERGY_STATUS);
  g.energy_raw += (uint32_t)(now - g.energy_last);
  g.energy_last = now;
  uint64_t whole = g.energy_raw >> g.energy_shift;
  uint64_t part = g.energy_raw & ((1ULL << g.energy_shift) - 1);
  return whole * 1000000ULL + ((part * 1000000ULL) >> g.energy_shift);
}

/* The 32-bit energy counter wraps after a few hours under load. */
void power_tick(void) {
  static uint64_t last;
  uint64_t now = time_ns();
  if (!(g.flags & POWER_RAPL) || now - last < 60000000000ULL) return;
  last = now;
  energy_uj();
}

void power_get_info(struct power_info *out) {
  *out = (struct power_info){0};
  out->profile = g_profile;
  out->flags = g.flags;
  out->idle_hint = (g.flags & POWER_DEEP_IDLE) ? g.deep_hint : 0;
  out->cpus = cpu_count();
  out->min_mhz = g.lowest * BUS_MHZ;
  out->base_mhz = g.guaranteed * BUS_MHZ;
  out->max_mhz = g.highest * BUS_MHZ;
  if (g.intel_msrs) out->mhz = field(msr(MSR_PERF_STATUS), 8) * BUS_MHZ;
  if (g.flags & POWER_TEMP) {
    uint64_t therm = msr(MSR_PACKAGE_THERM_STATUS);
    out->temp_c = (therm & (1ULL << 31)) ? (int32_t)g.tjmax - (int32_t)(field(therm, 16) & 0x7F) : 0;
  }
  if (g.flags & POWER_RAPL) out->energy_uj = energy_uj();
  for (unsigned i = 0; i < cpu_count(); i++) out->timer_irqs += cpu_at(i)->ticks;
  struct sched_stats st;
  sched_get_stats(&st);
  out->idle_ns = st.idle_ns;
  out->uptime_ns = time_ns();
}
