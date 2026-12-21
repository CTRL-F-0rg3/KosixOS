#include "proc.h"
#include "dev/input.h"
#include "kscheme.h"
#include "kipc.h"
#include "dev/devio.h"
#include "arch.h"
#include "console.h"
#include "elf.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "power.h"
#include "smp.h"
#include "x86.h"

#define KSTACK_PAGES 4
#define MSR_FS_BASE 0xC0000100U
#define MSR_GS_BASE 0xC0000101U
#define SPAWN_BLOCK_MAX 65536ULL
#define AT_NULL 0
#define AT_PHDR 3
#define AT_PHENT 4
#define AT_PHNUM 5
#define AT_PAGESZ 6
#define AT_ENTRY 9
#define AT_UID 11
#define AT_EUID 12
#define AT_GID 13
#define AT_EGID 14
#define AT_SECURE 23
#define AT_RANDOM 25

#define IDLE_STACK 8192

static proc_t g_procs[PROC_MAX];
static proc_t g_ap_idle[SMP_MAX_CPUS];
static int g_next_pid = 1;
static volatile uint64_t g_ticks;
static uint8_t g_idle_stack[SMP_MAX_CPUS][IDLE_STACK] __attribute__((aligned(16)));

#define g_current (this_cpu()->current)
#define g_idle (this_cpu()->idle)

extern struct trapframe *trap_return(struct trapframe *tf);

#define NS_PER_TICK (1000000000ULL / PROC_TICK_HZ)
/* The time keeping CPU sleeps at most this long without a deadline. */
#define IDLE_MAX_NS 1000000000ULL

/* With a steady TSC the clock no longer counts ticks, so the tick may stop. */
static bool g_tsc_clock;
static uint64_t g_clock_base;
/* Tick at which the sleeping time keeping CPU wakes up; 0 while it ticks. */
static volatile uint64_t g_wake_tick;

void time_init(void) {
  if (!power_tickless()) return;
  g_clock_base = tsc_ns() - g_ticks * NS_PER_TICK;
  g_tsc_clock = true;
}

uint64_t time_ns(void) { return g_tsc_clock ? tsc_ns() - g_clock_base : g_ticks * NS_PER_TICK; }
uint64_t time_ticks(void) { return time_ns() / NS_PER_TICK; }

proc_t *proc_current(void) { return this_cpu()->current; }

proc_t *proc_by_pid(int pid) {
  for (int i = 0; i < PROC_MAX; i++) {
    if (g_procs[i].state != P_FREE && g_procs[i].pid == pid) return &g_procs[i];
  }
  return NULL;
}

proc_t *proc_alive(int pid) {
  proc_t *p = proc_by_pid(pid);
  return (p != NULL && p->state != P_ZOMBIE) ? p : NULL;
}

proc_t *proc_at(int index) {
  if (index < 0 || index >= PROC_MAX || g_procs[index].state == P_FREE) return NULL;
  return &g_procs[index];
}

static uint64_t next_deadline(void) {
  uint64_t next = UINT64_MAX;
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *p = &g_procs[i];
    if (p->state == P_BLOCKED && p->deadline != 0 && p->deadline < next) next = p->deadline;
  }
  return next;
}

/* Stops the periodic tick: the other CPUs sleep until an IPI, the time
   keeping one until the nearest deadline. Runs with interrupts disabled. */
static void stop_tick(struct cpu *c) {
  if (!g_tsc_clock) return;
  c->tickless = true;
  if (c->index != 0) {
    apic_timer_stop();
    return;
  }
  bkl_lock();
  uint64_t now = time_ns();
  uint64_t wake = now + IDLE_MAX_NS;
  uint64_t next = next_deadline();
  if (next != UINT64_MAX && next * NS_PER_TICK < wake) wake = next * NS_PER_TICK;
  g_wake_tick = wake / NS_PER_TICK;
  bkl_unlock();
  apic_timer_oneshot(wake > now ? wake - now : 1);
}

static void restart_tick(struct cpu *c) {
  if (!c->tickless) return;
  c->tickless = false;
  if (c->index == 0) g_wake_tick = 0;
  apic_timer_periodic();
}

static __attribute__((noreturn)) void idle_loop(void) {
  struct cpu *c = this_cpu();
  for (;;) {
    __asm__ volatile("cli");
    if (c->need_resched) {
      __asm__ volatile("int %0" : : "i"(VEC_YIELD));
      continue;
    }
    power_cpu_update(c);
    stop_tick(c);
    power_idle(c, c->index == 0);
  }
}

bool proc_is_idle(const proc_t *p) { return p != NULL && p->idle; }

static proc_t *alloc_slot(void) {
  for (int i = 0; i < PROC_MAX; i++) {
    if (g_procs[i].state == P_FREE) {
      memset(&g_procs[i], 0, sizeof(proc_t));
      fpu_reset(g_procs[i].fpu);
      g_procs[i].vt_mask = 1u << VT_GRAPHICS;
      g_procs[i].pid = g_next_pid++;
      g_procs[i].group = &g_procs[i];
      g_procs[i].started = time_ticks();
      sched_entity_init(&g_procs[i].se, NULL);
      return &g_procs[i];
    }
  }
  return NULL;
}

static void set_name(proc_t *p, const char *name) {
  size_t n = 0;
  while (name[n] && n + 1 < sizeof(p->name)) {
    p->name[n] = name[n];
    n++;
  }
  p->name[n] = 0;
}

static void setup_idle(proc_t *p, unsigned cpu) {
  set_name(p, "idle");
  p->idle = true;
  p->space = vmm_kernel_space();
  p->kstack_top = (uint64_t)(g_idle_stack[cpu] + IDLE_STACK);
  struct trapframe *tf = (struct trapframe *)(p->kstack_top - sizeof(struct trapframe));
  memset(tf, 0, sizeof(*tf));
  tf->rip = (uint64_t)idle_loop;
  tf->cs = GDT_KCODE;
  tf->ss = GDT_KDATA;
  tf->rsp = p->kstack_top;
  tf->rflags = 0x202;
  p->tf = tf;
  p->state = P_READY;
}

void proc_init(void) {
  sched_init();
  proc_t *idle = alloc_slot();
  setup_idle(idle, 0);
  this_cpu()->idle = idle;
  this_cpu()->current = idle;
}

/* Idle threads of the other CPUs live outside the process table: they are
   never listed, signalled or waited for. */
bool proc_create_idle(unsigned cpu) {
  if (cpu == 0 || cpu >= SMP_MAX_CPUS) return false;
  proc_t *p = &g_ap_idle[cpu];
  memset(p, 0, sizeof(*p));
  fpu_reset(p->fpu);
  sched_entity_init(&p->se, NULL);
  setup_idle(p, cpu);
  return true;
}

static uint64_t load_space(const void *image, size_t size, struct elf_info *info) {
  uint64_t space = vmm_space_create();
  if (space == 0) return 0;
  uint64_t flags = irq_save();
  uint64_t old = read_cr3();
  write_cr3(space);
  int rc = elf_load_info(image, size, info);
  write_cr3(old);
  irq_restore(flags);
  uint64_t stack = PROC_USER_STACK_TOP - PROC_USER_STACK_RESERVE;
  if (rc == 0 && !vmm_reserve_in(space, stack, PROC_USER_STACK_RESERVE, VMM_READ | VMM_WRITE)) rc = -1;
  if (rc != 0) {
    vmm_space_destroy(space);
    return 0;
  }
  return space;
}

static struct trapframe *user_frame(const proc_t *p) {
  return (struct trapframe *)(p->kstack_top - sizeof(struct trapframe));
}

static void enter_user(proc_t *p, uint64_t entry, uint64_t sp) {
  struct trapframe *tf = user_frame(p);
  memset(tf, 0, sizeof(*tf));
  tf->rip = entry;
  tf->cs = GDT_UCODE;
  tf->ss = GDT_UDATA;
  tf->rsp = sp;
  tf->rflags = 0x202;
  tf->rdi = (uint64_t)p->pid;
  p->tf = tf;
}

static proc_t *spawn_image(const char *name, const void *image, size_t size, uint32_t caps, struct elf_info *info) {
  proc_t *p = alloc_slot();
  if (p == NULL) return NULL;
  p->kstack = pmm_alloc_pages_zeroed(KSTACK_PAGES);
  if (p->kstack != 0) p->space = load_space(image, size, info);
  if (p->space == 0) {
    if (p->kstack) pmm_free_pages(p->kstack, KSTACK_PAGES);
    p->state = P_FREE;
    return NULL;
  }
  p->kstack_top = (uint64_t)phys_to_virt(p->kstack) + KSTACK_PAGES * 4096ULL;
  enter_user(p, info->entry, PROC_USER_STACK_TOP - 64);
  p->caps = caps;
  p->mmap_next = PROC_MMAP_BASE;
  set_name(p, name);
  return p;
}

int proc_spawn_elf(const char *name, const void *image, size_t size, uint32_t caps) {
  struct elf_info info;
  proc_t *p = spawn_image(name, image, size, caps, &info);
  if (p == NULL) return -1;
  p->state = P_READY;
  sched_enqueue(p, ENQUEUE_NEW);
  kprintf("[proc] spawned %s pid=%d entry=%p\n", p->name, p->pid, (void *)info.entry);
  return p->pid;
}

static bool stack_put(uint64_t space, uint64_t va, const void *data, uint64_t len) {
  return vmm_copy(space, va, (void *)data, len, true);
}

static uint64_t entropy(void) {
  uint32_t lo, hi;
  __asm__ volatile("rdtsc" : "=a"(lo), "=d"(hi));
  uint64_t x = ((uint64_t)hi << 32 | lo) ^ (g_ticks * 0x9E3779B97F4A7C15ULL);
  x ^= x >> 33;
  x *= 0xFF51AFD7ED558CCDULL;
  return x ^ (x >> 29);
}

static uint64_t setup_stack(uint64_t space, const struct spawn_args *args, const struct elf_info *info, const struct cred *cred) {
  uint32_t count = args->argc + args->envc;
  uint64_t ptrs[256];
  if (count > 254 || args->len > SPAWN_BLOCK_MAX) return 0;
  uint64_t sp = PROC_USER_STACK_TOP - 16;
  uint64_t off = 0;
  for (uint32_t i = 0; i < count; i++) {
    uint64_t n = 0;
    while (off + n < args->len && args->block[off + n] != 0) n++;
    if (off + n >= args->len) return 0;
    sp -= n + 1;
    if (!stack_put(space, sp, args->block + off, n + 1)) return 0;
    ptrs[i] = sp;
    off += n + 1;
  }
  uint64_t random[2] = {entropy(), entropy()};
  sp = (sp - 16) & ~15ULL;
  uint64_t random_at = sp;
  if (!stack_put(space, sp, random, 16)) return 0;

  uint64_t auxv[] = {AT_PHDR, info->phdr, AT_PHENT, info->phent, AT_PHNUM, info->phnum,
                     AT_PAGESZ, 4096, AT_ENTRY, info->entry, AT_UID, cred->uid, AT_EUID, cred->uid,
                     AT_GID, cred->gid, AT_EGID, cred->gid, AT_SECURE, 0, AT_RANDOM, random_at, AT_NULL, 0};
  uint64_t words = 1 + args->argc + 1 + args->envc + 1 + sizeof(auxv) / 8;
  sp -= words * 8;
  sp &= ~15ULL;
  uint64_t at = sp;
  uint64_t argc = args->argc, zero = 0;
  if (!stack_put(space, at, &argc, 8)) return 0;
  at += 8;
  for (uint32_t i = 0; i < args->argc; i++, at += 8) stack_put(space, at, &ptrs[i], 8);
  stack_put(space, at, &zero, 8);
  at += 8;
  for (uint32_t i = 0; i < args->envc; i++, at += 8) stack_put(space, at, &ptrs[args->argc + i], 8);
  stack_put(space, at, &zero, 8);
  at += 8;
  if (!stack_put(space, at, auxv, sizeof(auxv))) return 0;
  return sp;
}

int proc_spawn_user(const char *name, const void *image, size_t size, const struct spawn_args *args) {
  struct elf_info info;
  proc_t *parent = g_current->group;
  proc_t *p = spawn_image(name, image, size, 0, &info);
  if (p == NULL) return -1;
  p->cred = parent->spawn_cred_set ? parent->spawn_cred : parent->cred;
  parent->spawn_cred_set = false;
  if (parent->spawn_caps_set) {
    p->caps = parent->spawn_caps;
    parent->spawn_caps_set = false;
  }
  uint64_t sp = setup_stack(p->space, args, &info, &p->cred);
  if (sp == 0) {
    vmm_space_destroy(p->space);
    pmm_free_pages(p->kstack, KSTACK_PAGES);
    p->state = P_FREE;
    return -2;
  }
  p->tf->rsp = sp;
  uint32_t nfds = args->fds ? args->nfds : PROC_STDIO;
  for (uint32_t i = 0; i < nfds && i < PROC_FD_MAX; i++) {
    int32_t fd = args->fds ? args->fds[i] : (int32_t)i;
    if (fd < 0 || fd >= PROC_FD_MAX || !parent->fds[fd].used) continue;
    p->fds[i] = parent->fds[fd];
    kfile_ref(p->fds[i].file);
  }
  p->parent = parent->pid;
  sched_entity_init(&p->se, &parent->se);
  p->state = P_READY;
  sched_enqueue(p, ENQUEUE_NEW);
  return p->pid;
}

static void stop_threads(proc_t *leader, int code);

static void drop_shm(proc_t *p) {
  for (int i = 0; i < PROC_SHM_MAX; i++) {
    if (p->shm[i].id != 0) shm_unref(p->shm[i].id);
    p->shm[i].id = 0;
  }
}

int proc_fork(void) {
  proc_t *self = g_current;
  proc_t *leader = self->group;
  proc_t *child = alloc_slot();
  if (child == NULL) return -1;
  child->kstack = pmm_alloc_pages_zeroed(KSTACK_PAGES);
  if (child->kstack != 0) child->space = vmm_space_clone(self->space);
  if (child->space == 0) {
    if (child->kstack) pmm_free_pages(child->kstack, KSTACK_PAGES);
    child->state = P_FREE;
    return -1;
  }
  child->kstack_top = (uint64_t)phys_to_virt(child->kstack) + KSTACK_PAGES * 4096ULL;
  struct trapframe *tf = user_frame(child);
  *tf = *user_frame(self);
  tf->rax = 0;
  child->tf = tf;
  fpu_save(child->fpu);
  child->fs_base = self->fs_base;
  child->gs_base = self->gs_base;
  child->fault_entry = leader->fault_entry;
  child->foreign_entry = leader->foreign_entry;
  child->caps = leader->caps;
  child->cred = leader->cred;
  child->vt_mask = leader->vt_mask;
  child->mmap_next = leader->mmap_next;
  memcpy(child->name, leader->name, sizeof(child->name));
  for (int i = 0; i < PROC_FD_MAX; i++) {
    child->fds[i] = leader->fds[i];
    if (child->fds[i].used) kfile_ref(child->fds[i].file);
  }
  for (int i = 0; i < PROC_SHM_MAX; i++) {
    child->shm[i] = leader->shm[i];
    if (child->shm[i].id != 0) shm_ref(child->shm[i].id);
  }
  child->parent = leader->pid;
  sched_entity_init(&child->se, &leader->se);
  child->state = P_READY;
  sched_enqueue(child, ENQUEUE_NEW);
  return child->pid;
}

int proc_exec(const char *name, const void *image, size_t size, const struct spawn_args *args) {
  proc_t *p = g_current;
  if (p->group != p) return -3;
  if (p->threads > 0) stop_threads(p, 0);
  if (p->threads > 0) return -4;
  struct elf_info info;
  uint64_t space = load_space(image, size, &info);
  if (space == 0) return -1;
  uint64_t sp = setup_stack(space, args, &info, &p->cred);
  if (sp == 0) {
    vmm_space_destroy(space);
    return -2;
  }
  drop_shm(p);
  uint64_t old = p->space;
  p->space = space;
  write_cr3(space);
  vmm_space_destroy(old);
  enter_user(p, info.entry, sp);
  fpu_reset(p->fpu);
  fpu_restore(p->fpu);
  proc_set_fs_base(0);
  proc_set_gs_base(0);
  p->mmap_next = PROC_MMAP_BASE;
  p->clear_tid = 0;
  p->fault_entry = 0;
  p->foreign_entry = 0;
  set_name(p, name);
  return 0;
}

int proc_spawn_thread(uint64_t entry, uint64_t stack, uint64_t tls, uint64_t clear_tid) {
  proc_t *leader = g_current->group;
  proc_t *t = alloc_slot();
  if (t == NULL) return -1;
  t->kstack = pmm_alloc_pages_zeroed(KSTACK_PAGES);
  if (t->kstack == 0) return -1;
  t->kstack_top = (uint64_t)phys_to_virt(t->kstack) + KSTACK_PAGES * 4096ULL;
  t->group = leader;
  t->space = leader->space;
  t->caps = leader->caps;
  t->vt_mask = leader->vt_mask;
  t->fs_base = tls;
  t->gs_base = 0;
  t->clear_tid = clear_tid;
  memcpy(t->name, leader->name, sizeof(t->name));

  struct trapframe *tf = (struct trapframe *)(t->kstack_top - sizeof(struct trapframe));
  memset(tf, 0, sizeof(*tf));
  tf->rip = entry;
  tf->cs = GDT_UCODE;
  tf->ss = GDT_UDATA;
  tf->rsp = stack;
  tf->rflags = 0x202;
  t->tf = tf;

  leader->threads++;
  sched_entity_init(&t->se, &leader->se);
  t->state = P_READY;
  sched_enqueue(t, ENQUEUE_NEW);
  return t->pid;
}

int proc_futex_wake(uint64_t key, uint32_t count) {
  int woken = 0;
  for (int i = 0; i < PROC_MAX && (uint32_t)woken < count; i++) {
    proc_t *p = &g_procs[i];
    if (p->state != P_BLOCKED || p->wait != W_FUTEX || p->wait_obj != key) continue;
    p->futex_woken = true;
    proc_wake(p);
    woken++;
  }
  return woken;
}

static void clear_child_tid(proc_t *t) {
  if (t->clear_tid == 0) return;
  uint64_t phys = vmm_backing(t->space, t->clear_tid);
  t->clear_tid = 0;
  if (phys == 0 || (phys & 3)) return;
  *(volatile uint32_t *)phys_to_virt(phys) = 0;
  proc_futex_wake(phys, UINT32_MAX);
}

void proc_block(proc_t *p, enum proc_wait wait, uint64_t obj, uint64_t deadline) {
  if (p->state == P_READY) sched_dequeue(p);
  p->state = P_BLOCKED;
  p->wait = wait;
  p->wait_obj = obj;
  p->deadline = deadline;
  if (p->se.cpu >= 0) smp_resched((unsigned)p->se.cpu);
  if (deadline != 0 && deadline < g_wake_tick) smp_resched(0);
}

void proc_wake(proc_t *p) {
  if (p->state != P_BLOCKED) return;
  p->state = P_READY;
  p->wait = W_NONE;
  sched_enqueue(p, ENQUEUE_WAKEUP);
}

void proc_wake_waiting(enum proc_wait wait, uint64_t obj) {
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *p = &g_procs[i];
    if (p->state == P_BLOCKED && p->wait == wait && p->wait_obj == obj) proc_wake(p);
  }
}

static bool on_cpu(const proc_t *p) { return p->se.cpu >= 0 || p == g_current; }

static void release(proc_t *p);
static void terminate(proc_t *leader, int code);

static void release_thread(proc_t *t) {
  proc_t *leader = t->group;
  pmm_free_pages(t->kstack, KSTACK_PAGES);
  t->kstack = 0;
  t->space = 0;
  t->released = true;
  t->state = P_FREE;
  leader->exited_exec += t->se.sum_exec;
  leader->threads--;
  if (leader->threads > 0) return;
  if (leader->state == P_BLOCKED && leader->wait == W_PARKED) {
    terminate(leader, 0);
  } else if (leader->state == P_ZOMBIE && !leader->released && !on_cpu(leader)) {
    release(leader);
  }
}

uint64_t proc_cpu_ns(const proc_t *leader) {
  uint64_t ns = leader->exited_exec;
  for (int i = 0; i < PROC_MAX; i++) {
    const proc_t *t = &g_procs[i];
    if (t->state != P_FREE && t->group == leader) ns += t->se.sum_exec;
  }
  return ns;
}

static void release(proc_t *p) {
  if (p->group != p) {
    release_thread(p);
    return;
  }
  if (p->threads > 0) return;
  drop_shm(p);
  if (!p->kthread) vmm_space_destroy(p->space);
  pmm_free_pages(p->kstack, KSTACK_PAGES);
  p->space = 0;
  p->kstack = 0;
  p->released = true;
  if (p->parent == 0 || proc_alive(p->parent) == NULL) p->state = P_FREE;
}

static void stop(proc_t *p, int code) {
  p->exit_code = code;
  if (p->state == P_READY) sched_dequeue(p);
  p->state = P_ZOMBIE;
  /* A thread running on this or another CPU is released by that CPU's
     next proc_schedule(), once it is off the thread's kernel stack. */
  if (p->se.cpu >= 0) smp_resched((unsigned)p->se.cpu);
}

static void stop_threads(proc_t *leader, int code) {
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *t = &g_procs[i];
    if (t == leader || t->group != leader || t->state == P_FREE || t->state == P_ZOMBIE) continue;
    stop(t, code);
    if (!on_cpu(t)) release(t);
  }
}

static void terminate(proc_t *leader, int code) {
  if (leader->parent == 0) kprintf("[proc] %s pid=%d exited code=%d\n", leader->name, leader->pid, code);
  stop_threads(leader, code);
  stop(leader, code);
  scheme_proc_exit(leader);
  ep_proc_exit(leader->pid);
  irq_proc_exit(leader->pid);
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *c = &g_procs[i];
    if (c->state == P_FREE || c->parent != leader->pid) continue;
    c->parent = 0;
    if (c->state == P_ZOMBIE && c->released) c->state = P_FREE;
  }
  if (leader->parent != 0) proc_wake_waiting(W_CHILD, (uint64_t)leader->parent);
  if (!on_cpu(leader)) release(leader);
}

void proc_kill_current(int code) {
  proc_t *p = g_current;
  if (p == g_idle) panic("idle killed");
  terminate(p->group, code);
}

void proc_exit_thread(int code) {
  proc_t *t = g_current;
  proc_t *leader = t->group;
  if (leader->threads == 0) {
    terminate(leader, code);
    return;
  }
  clear_child_tid(t);
  if (t == leader) {
    proc_block(t, W_PARKED, 0, 0);
    return;
  }
  stop(t, code);
}

static bool is_ancestor(const proc_t *anc, const proc_t *p) {
  for (int depth = 0; p != NULL && depth < PROC_MAX; depth++) {
    if (p->parent == anc->pid) return true;
    p = p->parent > 0 ? proc_alive(p->parent) : NULL;
  }
  return false;
}

static bool may_signal(const proc_t *me, const proc_t *target) {
  if (target == me || cred_is_root(&me->cred)) return true;
  if (target->kthread || cred_is_root(&target->cred)) return false;
  return target->cred.uid == me->cred.uid || is_ancestor(me, target);
}

int proc_kill(int pid, int code) {
  proc_t *p = proc_alive(pid);
  if (p == NULL || p == g_idle) return -1;
  proc_t *leader = p->group;
  if (!may_signal(g_current->group, leader)) return -2;
  terminate(leader, code);
  return 0;
}

bool cred_is_root(const struct cred *c) { return c->uid == 0; }

bool cred_in_group(const struct cred *c, uint32_t gid) {
  if (c->gid == gid) return true;
  for (uint32_t i = 0; i < c->ngroups && i < CRED_GROUPS; i++) {
    if (c->groups[i] == gid) return true;
  }
  return false;
}

/* An unprivileged process may only narrow its own credentials: keep its uid,
   pick one of its groups as the primary one and drop supplementary groups. */
static bool narrows(const struct cred *old, const struct cred *c) {
  if (c->uid != old->uid || !cred_in_group(old, c->gid)) return false;
  for (uint32_t i = 0; i < c->ngroups; i++) {
    if (!cred_in_group(old, c->groups[i])) return false;
  }
  return true;
}

int proc_set_cred(int pid, const struct cred *c, uint32_t flags) {
  proc_t *me = g_current->group;
  if (c->ngroups > CRED_GROUPS) return -1;
  bool root = cred_is_root(&me->cred);
  if (flags & CRED_NEXT_SPAWN) {
    if (!root && !narrows(&me->cred, c)) return -2;
    me->spawn_cred = *c;
    me->spawn_cred_set = true;
    return 0;
  }
  proc_t *target = pid == 0 ? me : proc_alive(pid);
  if (target == NULL || target->kthread) return -1;
  target = target->group;
  if (!root && (target != me || !narrows(&me->cred, c))) return -2;
  target->cred = *c;
  return 0;
}

int64_t proc_wait_child(int pid, bool nonblock, int *code) {
  proc_t *me = g_current->group;
  bool any = false;
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *c = &g_procs[i];
    if (c->state == P_FREE || c->parent != me->pid || (pid > 0 && c->pid != pid)) continue;
    any = true;
    if (c->state == P_ZOMBIE && c->released) {
      *code = c->exit_code;
      c->state = P_FREE;
      return c->pid;
    }
  }
  if (!any) return -1;
  if (nonblock) return 0;
  proc_block(g_current, W_CHILD, (uint64_t)me->pid, 0);
  return -2;
}

void proc_set_fs_base(uint64_t base) {
  g_current->fs_base = base;
  wrmsr(MSR_FS_BASE, base);
}

void proc_set_gs_base(uint64_t base) {
  g_current->gs_base = base;
  wrmsr(MSR_GS_BASE, base);
}

void proc_poke(proc_t *p) {
  p->poked = true;
  if (p->state == P_BLOCKED && (p->wait == W_INPUT || p->wait == W_IPC_RECV)) proc_wake(p);
}

void proc_request_resched(void) {
  if (g_current != NULL && g_current != g_idle && g_current->state == P_RUNNING) {
    sched_yield_current(g_current);
  } else {
    sched_set_need_resched();
  }
}

void proc_tick(void) {
  struct cpu *c = this_cpu();
  c->ticks++;
  power_cpu_update(c);
  if (c->index == 0) {
    g_ticks++;
    uint64_t now = time_ticks();
    for (int i = 0; i < PROC_MAX; i++) {
      proc_t *p = &g_procs[i];
      if (p->state == P_BLOCKED && p->deadline != 0 && now >= p->deadline) {
        p->timer_wakeups++;
        proc_wake(p);
      }
    }
    power_tick();
  }
  sched_tick(c->current, c->current == c->idle);
}

struct trapframe *proc_schedule(struct trapframe *tf) {
  struct cpu *cpu = this_cpu();
  proc_t *g_idle_l = cpu->idle;
  g_current->tf = tf;
  if (!sched_need_resched() && g_current->state == P_RUNNING) return tf;
  sched_clear_need_resched();

  proc_t *prev = g_current;
  /* The running process is never on the run queue; a wake-up that raced
     with its own block leaves it READY, so READY counts as runnable too. */
  bool runnable = prev->state == P_RUNNING || prev->state == P_READY;
  if (prev->state == P_RUNNING) prev->state = P_READY;
  proc_t *next = sched_pick_next(prev, runnable && prev != g_idle_l, prev == g_idle_l);
  if (next == NULL) next = g_idle_l;

  next->state = P_RUNNING;
  if (prev != next) {
    fpu_save(prev->fpu);
    fpu_restore(next->fpu);
    /* The BKL depth belongs to the thread: a kthread that switched away
       inside irq_save() gets its depth back when it resumes. trap_return
       drops the one level taken by the trap itself. */
    uint32_t depth = bkl_depth();
    prev->lock_depth = depth > 0 ? depth - 1 : 0;
    bkl_set_depth(next->lock_depth + 1);
  }
  if (next != g_idle_l) restart_tick(cpu);
  cpu->current = next;
  arch_set_kernel_stack(next->kstack_top);
  if ((read_cr3() & 0x000FFFFFFFFFF000ULL) != next->space) write_cr3(next->space);
  if (prev->fs_base != next->fs_base) wrmsr(MSR_FS_BASE, next->fs_base);
  if (prev->gs_base != next->gs_base) wrmsr(MSR_GS_BASE, next->gs_base);
  if (prev->state == P_ZOMBIE && !prev->released) release(prev);
  return next->tf;
}

proc_t *proc_create_kthread(const char *name, uint64_t entry, uint64_t arg0, uint64_t arg1) {
  uint64_t irq = irq_save();
  proc_t *p = alloc_slot();
  if (p == NULL) {
    irq_restore(irq);
    return NULL;
  }
  p->kthread = true;
  p->state = P_BLOCKED;
  irq_restore(irq);

  p->kstack = pmm_alloc_pages_zeroed(KSTACK_PAGES);
  if (p->kstack == 0) {
    p->state = P_FREE;
    return NULL;
  }
  set_name(p, name);
  p->space = vmm_kernel_space();
  p->kstack_top = (uint64_t)phys_to_virt(p->kstack) + KSTACK_PAGES * 4096ULL;
  struct trapframe *tf = (struct trapframe *)(p->kstack_top - sizeof(struct trapframe));
  memset(tf, 0, sizeof(*tf));
  tf->rip = entry;
  tf->cs = GDT_KCODE;
  tf->ss = GDT_KDATA;
  tf->rsp = (((uint64_t)tf) & ~15ULL) - 8;
  tf->rflags = 0x202;
  tf->rdi = arg0;
  tf->rsi = arg1;
  p->tf = tf;
  p->caps = CAP_FB | CAP_INPUT | CAP_BLK | CAP_POWER | CAP_DEV;

  irq = irq_save();
  p->state = P_READY;
  sched_enqueue(p, ENQUEUE_NEW);
  irq_restore(irq);
  return p;
}

static __attribute__((noreturn)) void enter_scheduler(void) {
  sched_set_need_resched();
  g_current->state = P_READY;
  struct trapframe *tf = proc_schedule(g_idle->tf);
  __asm__ volatile("movq %0, %%rax; jmp trap_return" : : "r"(tf) : "rax", "memory");
  __builtin_unreachable();
}

void proc_start(void) {
  smp_start();
  __asm__ volatile("cli");
  bkl_lock();
  enter_scheduler();
}

/* Called on an application processor with the BKL held. */
void proc_ap_start(void) {
  struct cpu *c = this_cpu();
  c->idle = &g_ap_idle[c->index];
  c->current = c->idle;
  arch_set_kernel_stack(c->idle->kstack_top);
  enter_scheduler();
}
