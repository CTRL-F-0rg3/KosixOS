/*
 * Local APIC, I/O APIC and timer calibration.
 *
 * Modern Intel laptops often gate the 8254 PIT clock, so the scheduler tick
 * comes from the local APIC timer. It is calibrated against the HPET, the
 * ACPI PM timer or, as a last resort, PIT channel 2. The same window measures
 * the TSC frequency, which then backs udelay() and the scheduler clock.
 * ISA interrupts (keyboard, mouse...) are routed through the I/O APIC using
 * the MADT interrupt source overrides. Without a MADT the kernel falls back to
 * the legacy PIC + PIT pair.
 */
#include "arch.h"
#include "console.h"
#include "dev/acpi.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "proc.h"
#include "x86.h"
#include <stdbool.h>
#include <stdint.h>

#define MSR_APIC_BASE 0x1BU
#define APIC_BASE_ENABLE (1ULL << 11)
#define APIC_BASE_X2APIC (1ULL << 10)

#define LAPIC_ID 0x20
#define LAPIC_TPR 0x80
#define LAPIC_EOI 0xB0
#define LAPIC_SVR 0xF0
#define LAPIC_ESR 0x280
#define LAPIC_LVT_TIMER 0x320
#define LAPIC_LVT_THERMAL 0x330
#define LAPIC_LVT_PERF 0x340
#define LAPIC_LVT_LINT0 0x350
#define LAPIC_LVT_LINT1 0x360
#define LAPIC_LVT_ERROR 0x370
#define LAPIC_TIMER_INIT 0x380
#define LAPIC_TIMER_CUR 0x390
#define LAPIC_TIMER_DIV 0x3E0

#define LVT_MASKED (1U << 16)
#define LVT_PERIODIC (1U << 17)
#define LVT_NMI (4U << 8)

#define IOAPIC_MAX 4
#define IOREDTBL 0x10
#define RED_MASKED (1U << 16)
#define RED_LEVEL (1U << 15)
#define RED_ACTIVE_LOW (1U << 13)

#define CALIBRATE_US 10000ULL

struct ioapic {
  volatile uint32_t *base;
  uint32_t gsi_base;
  uint32_t count;
};

static bool g_active;
static bool g_x2;
static volatile uint32_t *g_lapic;
static uint32_t g_bsp_id;
static struct ioapic g_ioapics[IOAPIC_MAX];
static unsigned g_ioapic_count;
static uint32_t g_isa_gsi[16];
static uint32_t g_isa_flags[16];
static uint64_t g_tsc_hz;
static const char *g_ref_name = "none";
static uint32_t g_per_tick;
static uint32_t g_timer_hz;

/* ---------------------------------------------------------------- TSC */

uint64_t tsc_read(void) {
  uint32_t lo, hi;
  __asm__ volatile("lfence; rdtsc" : "=a"(lo), "=d"(hi));
  return ((uint64_t)hi << 32) | lo;
}

uint64_t tsc_hz(void) { return g_tsc_hz; }

uint64_t tsc_ns(void) {
  if (g_tsc_hz == 0) return time_ns();
  uint64_t t = tsc_read();
  return (t / g_tsc_hz) * 1000000000ULL + ((t % g_tsc_hz) * 1000000000ULL) / g_tsc_hz;
}

void udelay(uint64_t us) {
  if (g_tsc_hz == 0) {
    for (uint64_t i = 0; i < us; i++) io_wait();
    return;
  }
  uint64_t end = tsc_read() + (g_tsc_hz / 1000000ULL) * us;
  while (tsc_read() < end) cpu_relax();
}

void mdelay(uint64_t ms) { udelay(ms * 1000ULL); }

/* ------------------------------------------------- reference clocks */

static volatile uint8_t *g_hpet;

static bool hpet_setup(void) {
  const uint8_t *t = acpi_table("HPET");
  if (t == NULL) return false;
  uint64_t addr;
  memcpy(&addr, t + 44, sizeof(addr));
  if (t[40] != 0 || addr == 0) return false;
  g_hpet = vmm_map_mmio(addr, 0x400);
  if (g_hpet == NULL) return false;
  uint64_t cap = *(volatile uint64_t *)g_hpet;
  if ((cap >> 32) == 0 || (cap >> 32) > 100000000ULL) return false;
  volatile uint64_t *conf = (volatile uint64_t *)(g_hpet + 0x10);
  *conf |= 1ULL;
  return true;
}

static void hpet_wait_us(uint64_t us) {
  uint64_t period_fs = *(volatile uint64_t *)g_hpet >> 32;
  uint64_t need = us * 1000000000ULL / period_fs;
  volatile uint32_t *counter = (volatile uint32_t *)(g_hpet + 0xF0);
  uint32_t start = *counter;
  while ((uint64_t)(uint32_t)(*counter - start) < need) cpu_relax();
}

static bool pmtimer_wait_us(uint64_t us) {
  uint32_t port = acpi_pm_timer_port();
  if (port == 0 || port > 0xFFFF) return false;
  uint32_t mask = acpi_pm_timer_32bit() ? 0xFFFFFFFFU : 0x00FFFFFFU;
  uint64_t need = us * 3579545ULL / 1000000ULL;
  uint32_t start = inl((uint16_t)port) & mask;
  uint64_t spins = 0;
  for (;;) {
    uint32_t now = inl((uint16_t)port) & mask;
    if (((now - start) & mask) >= need) return true;
    if (++spins > 200000000ULL) return false;
  }
}

/* PIT channel 2 in one-shot mode, polled through port 0x61 bit 5. */
static bool pit_wait_us(uint64_t us) {
  uint32_t count = (uint32_t)(1193182ULL * us / 1000000ULL);
  if (count > 0xFFFF) count = 0xFFFF;
  outb(0x61, (uint8_t)((inb(0x61) & ~0x02) | 0x01));
  outb(0x43, 0xB0);
  outb(0x42, count & 0xFF);
  outb(0x42, (count >> 8) & 0xFF);
  uint8_t v = inb(0x61) & ~0x01;
  outb(0x61, v);
  outb(0x61, v | 0x01);
  for (uint64_t spins = 0; (inb(0x61) & 0x20) == 0; spins++) {
    if (spins > 50000000ULL) return false;
  }
  return true;
}

enum ref_clock { REF_NONE, REF_HPET, REF_PM, REF_PIT };
static enum ref_clock g_ref;

static void pick_reference(void) {
  if (hpet_setup()) {
    g_ref = REF_HPET;
    g_ref_name = "HPET";
  } else if (acpi_pm_timer_port() != 0) {
    g_ref = REF_PM;
    g_ref_name = "ACPI PM";
  } else {
    g_ref = REF_PIT;
    g_ref_name = "PIT";
  }
}

static bool ref_wait_us(uint64_t us) {
  switch (g_ref) {
  case REF_HPET: hpet_wait_us(us); return true;
  case REF_PM: return pmtimer_wait_us(us);
  case REF_PIT: return pit_wait_us(us);
  default: return false;
  }
}

/* CPUID 0x15/0x16 give the nominal TSC frequency on recent Intel parts. */
static uint64_t cpuid_tsc_hz(void) {
  uint32_t a, b, c, d;
  __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "a"(0), "c"(0));
  uint32_t max = a;
  if (max >= 0x15) {
    __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "a"(0x15), "c"(0));
    if (a != 0 && b != 0 && c != 0) return (uint64_t)c * b / a;
  }
  if (max >= 0x16) {
    __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "a"(0x16), "c"(0));
    if ((a & 0xFFFF) != 0) return (uint64_t)(a & 0xFFFF) * 1000000ULL;
  }
  return 0;
}

/* -------------------------------------------------------- local APIC */

static uint32_t lapic_read(uint32_t reg) {
  if (g_x2) return (uint32_t)rdmsr(0x800U + (reg >> 4));
  return g_lapic[reg / 4];
}

static void lapic_write(uint32_t reg, uint32_t v) {
  if (g_x2) {
    wrmsr(0x800U + (reg >> 4), v);
  } else {
    g_lapic[reg / 4] = v;
  }
}

void apic_eoi(void) {
  if (g_active) lapic_write(LAPIC_EOI, 0);
}

uint32_t apic_id(void) {
  if (!g_active) return 0;
  return g_x2 ? lapic_read(LAPIC_ID) : lapic_read(LAPIC_ID) >> 24;
}

bool apic_active(void) { return g_active; }

static bool cpu_has_apic(void) {
  uint32_t a, b, c, d;
  __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "a"(1), "c"(0));
  return (d & (1U << 9)) != 0;
}

/* ---------------------------------------------------------- I/O APIC */

static uint32_t ioapic_read(const struct ioapic *io, uint32_t reg) {
  io->base[0] = reg;
  return io->base[4];
}

static void ioapic_write(const struct ioapic *io, uint32_t reg, uint32_t v) {
  io->base[0] = reg;
  io->base[4] = v;
}

static const struct ioapic *ioapic_for(uint32_t gsi) {
  for (unsigned i = 0; i < g_ioapic_count; i++) {
    const struct ioapic *io = &g_ioapics[i];
    if (gsi >= io->gsi_base && gsi < io->gsi_base + io->count) return io;
  }
  return NULL;
}

static void route_isa(unsigned irq, bool masked) {
  uint32_t gsi = g_isa_gsi[irq];
  const struct ioapic *io = ioapic_for(gsi);
  if (io == NULL) return;
  uint32_t pin = gsi - io->gsi_base;
  uint32_t lo = (uint32_t)(IRQ_BASE + irq) | g_isa_flags[irq] | (masked ? RED_MASKED : 0);
  ioapic_write(io, IOREDTBL + pin * 2 + 1, g_x2 ? (g_bsp_id & 0xFF) << 24 : g_bsp_id << 24);
  ioapic_write(io, IOREDTBL + pin * 2, lo);
}

static uint32_t mps_flags(uint16_t flags) {
  uint32_t out = 0;
  if ((flags & 3) == 3) out |= RED_ACTIVE_LOW;
  if (((flags >> 2) & 3) == 3) out |= RED_LEVEL;
  return out;
}

static uint64_t parse_madt(void) {
  const uint8_t *madt = acpi_table("APIC");
  if (madt == NULL) return 0;
  uint32_t len;
  uint32_t lapic32;
  memcpy(&len, madt + 4, 4);
  memcpy(&lapic32, madt + 36, 4);
  uint64_t lapic = lapic32;
  for (unsigned i = 0; i < 16; i++) {
    g_isa_gsi[i] = i;
    g_isa_flags[i] = 0;
  }
  for (uint32_t off = 44; off + 2 <= len;) {
    uint8_t type = madt[off];
    uint8_t elen = madt[off + 1];
    if (elen < 2 || off + elen > len) break;
    const uint8_t *e = madt + off;
    if (type == 1 && elen >= 12 && g_ioapic_count < IOAPIC_MAX) {
      uint32_t addr, gsi;
      memcpy(&addr, e + 4, 4);
      memcpy(&gsi, e + 8, 4);
      struct ioapic *io = &g_ioapics[g_ioapic_count];
      io->base = vmm_map_mmio(addr, 0x20);
      if (io->base != NULL) {
        io->gsi_base = gsi;
        io->count = ((ioapic_read(io, 1) >> 16) & 0xFF) + 1;
        g_ioapic_count++;
      }
    } else if (type == 2 && elen >= 10) {
      uint8_t src = e[3];
      uint32_t gsi;
      uint16_t flags;
      memcpy(&gsi, e + 4, 4);
      memcpy(&flags, e + 8, 2);
      if (src < 16) {
        g_isa_gsi[src] = gsi;
        g_isa_flags[src] = mps_flags(flags);
      }
    } else if (type == 5 && elen >= 12) {
      memcpy(&lapic, e + 4, 8);
    }
    off += elen;
  }
  return lapic;
}

bool apic_init(unsigned hz) {
  if (!cpu_has_apic()) return false;
  uint64_t lapic_phys = parse_madt();
  if (lapic_phys == 0 || g_ioapic_count == 0) return false;

  uint64_t base = rdmsr(MSR_APIC_BASE);
  g_x2 = (base & APIC_BASE_X2APIC) != 0;
  if (!g_x2) {
    g_lapic = vmm_map_mmio(base & 0x000FFFFFFFFFF000ULL, 0x1000);
    if (g_lapic == NULL) return false;
  }
  wrmsr(MSR_APIC_BASE, base | APIC_BASE_ENABLE);
  g_active = true;
  g_bsp_id = apic_id();

  lapic_write(LAPIC_TPR, 0);
  lapic_write(LAPIC_LVT_LINT0, LVT_MASKED);
  lapic_write(LAPIC_LVT_LINT1, LVT_NMI);
  lapic_write(LAPIC_LVT_ERROR, LVT_MASKED);
  lapic_write(LAPIC_LVT_THERMAL, LVT_MASKED);
  lapic_write(LAPIC_LVT_PERF, LVT_MASKED);
  lapic_write(LAPIC_ESR, 0);
  lapic_write(LAPIC_SVR, 0x100U | VEC_SPURIOUS);

  pic_init();
  pic_disable();
  for (unsigned irq = 0; irq < 16; irq++) {
    if (irq != 2) route_isa(irq, true);
  }

  /* Calibrate: LAPIC timer (divide by 16) and TSC over a 10 ms window. */
  pick_reference();
  lapic_write(LAPIC_TIMER_DIV, 0x3);
  lapic_write(LAPIC_LVT_TIMER, LVT_MASKED | VEC_TIMER);
  lapic_write(LAPIC_TIMER_INIT, 0xFFFFFFFFU);
  uint64_t tsc0 = tsc_read();
  bool ok = ref_wait_us(CALIBRATE_US);
  uint32_t elapsed = 0xFFFFFFFFU - lapic_read(LAPIC_TIMER_CUR);
  uint64_t tsc1 = tsc_read();
  lapic_write(LAPIC_TIMER_INIT, 0);

  if (ok && elapsed > 1000) {
    g_tsc_hz = (tsc1 - tsc0) * (1000000ULL / CALIBRATE_US);
  } else {
    /* No working reference clock: trust CPUID and derive the LAPIC rate. */
    g_tsc_hz = cpuid_tsc_hz();
    if (g_tsc_hz == 0) {
      g_active = false;
      kprintf("[apic] brak zegara odniesienia, powrót do PIT\n");
      return false;
    }
    g_ref_name = "CPUID";
    lapic_write(LAPIC_TIMER_INIT, 0xFFFFFFFFU);
    udelay(CALIBRATE_US);
    elapsed = 0xFFFFFFFFU - lapic_read(LAPIC_TIMER_CUR);
    lapic_write(LAPIC_TIMER_INIT, 0);
  }

  uint64_t per_tick = (uint64_t)elapsed * (1000000ULL / CALIBRATE_US) / hz;
  if (per_tick == 0) per_tick = 1;
  g_per_tick = (uint32_t)per_tick;
  g_timer_hz = hz;
  lapic_write(LAPIC_LVT_TIMER, LVT_PERIODIC | VEC_TIMER);
  lapic_write(LAPIC_TIMER_INIT, (uint32_t)per_tick);

  kprintf("[apic] %s id=%u ioapic=%u timer=%lu/tick ref=%s tsc=%lu MHz\n", g_x2 ? "x2apic" : "xapic",
          g_bsp_id, g_ioapic_count, per_tick, g_ref_name, g_tsc_hz / 1000000ULL);
  return true;
}

/* ------------------------------------------------------------- SMP */

#define LAPIC_ICR_LO 0x300
#define LAPIC_ICR_HI 0x310
#define ICR_PENDING (1U << 12)
#define ICR_ASSERT (1U << 14)
#define ICR_NMI (4U << 8)
#define ICR_ALL_BUT_SELF (3U << 18)

uint32_t apic_bsp_id(void) { return g_bsp_id; }

/* Local APIC of an application processor: same mode and timer as the BSP. */
void apic_ap_init(void) {
  if (!g_active) return;
  uint64_t base = rdmsr(MSR_APIC_BASE) | APIC_BASE_ENABLE;
  if (g_x2) {
    wrmsr(MSR_APIC_BASE, base);
    base |= APIC_BASE_X2APIC;
  }
  wrmsr(MSR_APIC_BASE, base);
  lapic_write(LAPIC_TPR, 0);
  lapic_write(LAPIC_LVT_LINT0, LVT_MASKED);
  lapic_write(LAPIC_LVT_LINT1, LVT_NMI);
  lapic_write(LAPIC_LVT_ERROR, LVT_MASKED);
  lapic_write(LAPIC_LVT_THERMAL, LVT_MASKED);
  lapic_write(LAPIC_LVT_PERF, LVT_MASKED);
  lapic_write(LAPIC_ESR, 0);
  lapic_write(LAPIC_SVR, 0x100U | VEC_SPURIOUS);
  lapic_write(LAPIC_TIMER_DIV, 0x3);
  apic_timer_periodic();
}

/* Tick-less idle: one interrupt after `ns`, none at all, or the periodic tick. */
void apic_timer_oneshot(uint64_t ns) {
  if (!g_active) return;
  uint64_t count = (uint64_t)g_per_tick * g_timer_hz * ns / 1000000000ULL;
  if (count == 0) count = 1;
  if (count > 0xFFFFFFFFULL) count = 0xFFFFFFFFULL;
  lapic_write(LAPIC_LVT_TIMER, VEC_TIMER);
  lapic_write(LAPIC_TIMER_INIT, (uint32_t)count);
}

void apic_timer_stop(void) {
  if (!g_active) return;
  lapic_write(LAPIC_LVT_TIMER, LVT_MASKED | VEC_TIMER);
  lapic_write(LAPIC_TIMER_INIT, 0);
}

void apic_timer_periodic(void) {
  if (!g_active) return;
  lapic_write(LAPIC_LVT_TIMER, LVT_PERIODIC | VEC_TIMER);
  lapic_write(LAPIC_TIMER_INIT, g_per_tick ? g_per_tick : 100000U);
}

static void icr_send(uint32_t dest, uint32_t low) {
  if (g_x2) {
    wrmsr(0x830U, ((uint64_t)dest << 32) | low);
    return;
  }
  for (int i = 0; i < 100000 && (lapic_read(LAPIC_ICR_LO) & ICR_PENDING); i++) cpu_relax();
  lapic_write(LAPIC_ICR_HI, dest << 24);
  lapic_write(LAPIC_ICR_LO, low);
}

void apic_send_ipi(uint32_t dest, uint8_t vec) {
  if (g_active) icr_send(dest, ICR_ASSERT | vec);
}

void apic_send_nmi_others(void) {
  if (g_active) icr_send(0, ICR_ASSERT | ICR_NMI | ICR_ALL_BUT_SELF);
}

/* -------------------------------------------- controller independent */

void irq_line_unmask(unsigned irq) {
  if (irq >= 16) return;
  if (g_active) {
    route_isa(irq, false);
  } else {
    pic_unmask(irq);
  }
}

void irq_line_mask(unsigned irq) {
  if (irq >= 16) return;
  if (g_active) {
    route_isa(irq, true);
  } else {
    pic_mask(irq);
  }
}

void irq_line_eoi(unsigned irq) {
  if (g_active) {
    apic_eoi();
  } else {
    pic_eoi(irq);
  }
}

void timer_init(unsigned hz) {
  if (apic_init(hz)) return;
  pic_init();
  pit_init(hz);
  pic_unmask(0);
  pick_reference();
  uint64_t t0 = tsc_read();
  if (ref_wait_us(CALIBRATE_US)) g_tsc_hz = (tsc_read() - t0) * (1000000ULL / CALIBRATE_US);
  kprintf("[timer] PIC/PIT %u Hz, tsc=%lu MHz\n", hz, g_tsc_hz / 1000000ULL);
}
