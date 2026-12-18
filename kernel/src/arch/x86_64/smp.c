/*
 * Application processor start-up (Limine MP protocol), per-CPU data, the
 * big kernel lock and inter-processor interrupts. See smp.h for the model.
 */
#include "smp.h"
#include "arch.h"
#include "console.h"
#include "limine.h"
#include "mm/vmm.h"
#include "proc.h"
#include "x86.h"

#define MSR_GS_BASE 0xC0000101U
#define MSR_KERNEL_GS_BASE 0xC0000102U
#define MSR_FS_BASE 0xC0000100U

__attribute__((used, section(".limine_requests"))) static volatile struct limine_mp_request g_mp_request = {
    .id = LIMINE_MP_REQUEST_ID, .revision = 0, .flags = 0};

static struct cpu g_cpus[SMP_MAX_CPUS];
static volatile unsigned g_online = 1;
static unsigned g_count = 1;
static volatile bool g_halting;

static volatile int32_t g_bkl_owner = -1;
static uint32_t g_bkl_depth;

/* ------------------------------------------------------- per-CPU data */

unsigned cpu_index(void) {
  uint16_t tr;
  __asm__ volatile("str %0" : "=r"(tr));
  if (tr < GDT_TSS) return 0;
  unsigned idx = (unsigned)(tr - GDT_TSS) / 16U;
  return idx < SMP_MAX_CPUS ? idx : 0;
}

struct cpu *this_cpu(void) {
  struct cpu *c = &g_cpus[cpu_index()];
  if (c->self == NULL) {
    c->self = c;
    c->index = (uint32_t)(c - g_cpus);
  }
  return c;
}

struct cpu *cpu_at(unsigned index) { return index < g_count ? &g_cpus[index] : NULL; }

unsigned cpu_count(void) { return g_count; }

/* --------------------------------------------------- big kernel lock */

static void flush_tlb_all(void) {
  uint64_t cr4;
  __asm__ volatile("mov %%cr4, %0" : "=r"(cr4));
  if (cr4 & (1ULL << 7)) {
    /* Toggling PGE drops global entries too (kernel half). */
    __asm__ volatile("mov %0, %%cr4; mov %1, %%cr4" : : "r"(cr4 & ~(1ULL << 7)), "r"(cr4) : "memory");
  } else {
    write_cr3(read_cr3());
  }
}

static void poll_ipis(struct cpu *c) {
  if (c->tlb_pending) {
    flush_tlb_all();
    __atomic_store_n(&c->tlb_pending, false, __ATOMIC_RELEASE);
  }
  if (g_halting) {
    for (;;) __asm__ volatile("cli; hlt");
  }
}

/* A shootdown that timed out stays pending: any later trap on that CPU
   flushes before it can run user code with the stale entries. */
void smp_poll_ipis(void) { poll_ipis(this_cpu()); }

void bkl_lock(void) {
  struct cpu *c = this_cpu();
  int32_t me = (int32_t)c->index;
  if (__atomic_load_n(&g_bkl_owner, __ATOMIC_RELAXED) == me) {
    g_bkl_depth++;
    return;
  }
  for (;;) {
    int32_t expected = -1;
    if (__atomic_compare_exchange_n(&g_bkl_owner, &expected, me, false, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED)) break;
    while (__atomic_load_n(&g_bkl_owner, __ATOMIC_RELAXED) != -1) {
      cpu_relax();
      poll_ipis(c);
    }
  }
  g_bkl_depth = 1;
}

void bkl_unlock(void) {
  if (__atomic_load_n(&g_bkl_owner, __ATOMIC_RELAXED) != (int32_t)cpu_index()) return;
  if (--g_bkl_depth == 0) __atomic_store_n(&g_bkl_owner, -1, __ATOMIC_RELEASE);
}

bool bkl_held(void) { return __atomic_load_n(&g_bkl_owner, __ATOMIC_RELAXED) == (int32_t)cpu_index(); }

uint32_t bkl_depth(void) { return bkl_held() ? g_bkl_depth : 0; }

void bkl_set_depth(uint32_t depth) {
  if (!bkl_held()) return;
  if (depth == 0) {
    g_bkl_depth = 0;
    __atomic_store_n(&g_bkl_owner, -1, __ATOMIC_RELEASE);
  } else {
    g_bkl_depth = depth;
  }
}

void bkl_trap_exit(void) {
  struct cpu *c = this_cpu();
  if (c->trap_nolock > 0) {
    c->trap_nolock--;
    return;
  }
  bkl_unlock();
}

/* -------------------------------------------------------------- IPIs */

void smp_resched(unsigned index) {
  struct cpu *c = cpu_at(index);
  if (c == NULL) return;
  c->need_resched = true;
  if (index != cpu_index() && c->online) apic_send_ipi(c->apic_id, VEC_RESCHED);
}

void smp_tlb_shootdown(uint64_t space) {
  if (g_online <= 1) return;
  unsigned me = cpu_index();
  bool all = space == 0 || space == vmm_kernel_space();
  bool waiting[SMP_MAX_CPUS] = {false};
  for (unsigned i = 0; i < g_count; i++) {
    struct cpu *c = &g_cpus[i];
    if (i == me || !c->online) continue;
    if (!all && (c->current == NULL || c->current->space != space)) continue;
    __atomic_store_n(&c->tlb_pending, true, __ATOMIC_RELEASE);
    apic_send_ipi(c->apic_id, VEC_TLB);
    waiting[i] = true;
  }
  uint64_t deadline = tsc_read() + tsc_hz() / 20U;
  for (unsigned i = 0; i < g_count; i++) {
    if (!waiting[i]) continue;
    while (__atomic_load_n(&g_cpus[i].tlb_pending, __ATOMIC_ACQUIRE)) {
      if (tsc_hz() != 0 && tsc_read() > deadline) {
        kprintf("[smp] cpu%u nie potwierdził TLB shootdown\n", i);
        break;
      }
      cpu_relax();
    }
  }
}

bool smp_handle_ipi(uint64_t vec) {
  if (vec == VEC_TLB) {
    poll_ipis(this_cpu());
    apic_eoi();
    return true;
  }
  if (vec == VEC_HALT || (vec == 2 && g_halting)) {
    for (;;) __asm__ volatile("cli; hlt");
  }
  return false;
}

void smp_halt_others(void) {
  if (g_online <= 1) return;
  g_halting = true;
  apic_send_nmi_others();
  /* The lock may have died with another CPU: take it over. */
  __atomic_store_n(&g_bkl_owner, (int32_t)cpu_index(), __ATOMIC_SEQ_CST);
  g_bkl_depth = 1;
}

/* ------------------------------------------------------------ start-up */

static void cpu_setup(unsigned index) {
  struct cpu *c = &g_cpus[index];
  c->self = c;
  c->index = index;
  wrmsr(MSR_KERNEL_GS_BASE, (uint64_t)c);
  wrmsr(MSR_GS_BASE, 0);
  wrmsr(MSR_FS_BASE, 0);
}

static void ap_entry(struct limine_mp_info *info) {
  unsigned index = (unsigned)info->extra_argument;
  write_cr3(vmm_kernel_space());
  /* Write protect in ring 0 like the BSP (vmm_init). */
  __asm__ volatile("mov %%cr0, %%rax; or $0x10000, %%rax; mov %%rax, %%cr0" : : : "rax");
  gdt_init_cpu(index);
  idt_load();
  syscall_init();
  fpu_cpu_init();
  cpu_setup(index);
  apic_ap_init();
  struct cpu *c = &g_cpus[index];
  c->apic_id = apic_id();
  c->idle_since = tsc_ns();
  __atomic_store_n(&c->online, true, __ATOMIC_RELEASE);
  __atomic_fetch_add(&g_online, 1, __ATOMIC_ACQ_REL);
  smp_ap_main(index);
}

void smp_ap_main(unsigned index) {
  (void)index;
  __asm__ volatile("cli");
  bkl_lock();
  proc_ap_start();
}

void smp_start(void) {
  struct cpu *bsp = this_cpu();
  cpu_setup(0);
  bsp->apic_id = apic_id();
  bsp->online = true;
  struct limine_mp_response *r = g_mp_request.response;
  if (r == NULL || r->cpu_count <= 1 || !apic_active()) {
    kprintf("[smp] 1 procesor\n");
    return;
  }
  unsigned next = 1;
  for (uint64_t i = 0; i < r->cpu_count && next < SMP_MAX_CPUS; i++) {
    struct limine_mp_info *info = r->cpus[i];
    if (info->lapic_id == r->bsp_lapic_id) continue;
    if (!proc_create_idle(next)) break;
    g_cpus[next].self = &g_cpus[next];
    g_cpus[next].index = next;
    g_cpus[next].apic_id = info->lapic_id;
    info->extra_argument = next;
    next++;
  }
  g_count = next;
  for (unsigned idx = 1; idx < next; idx++) {
    for (uint64_t i = 0; i < r->cpu_count; i++) {
      struct limine_mp_info *info = r->cpus[i];
      if (info->lapic_id != r->bsp_lapic_id && info->extra_argument == idx) {
        __atomic_store_n(&info->goto_address, ap_entry, __ATOMIC_RELEASE);
      }
    }
  }
  uint64_t deadline = tsc_read() + tsc_hz();
  while (g_online < next && tsc_read() < deadline) cpu_relax();
  unsigned online = g_online;
  kprintf("[smp] %u procesorów logicznych (%u uruchomionych)%s\n", (unsigned)r->cpu_count, online,
          r->cpu_count > SMP_MAX_CPUS ? ", limit jądra" : "");
}
