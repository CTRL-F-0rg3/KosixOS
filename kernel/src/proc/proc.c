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
#include "x86.h"

#define KSTACK_PAGES 4
#define MSR_FS_BASE 0xC0000100U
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

static proc_t g_procs[PROC_MAX];
static proc_t *g_current;
static proc_t *g_idle;
static int g_next_pid = 1;
static volatile uint64_t g_ticks;
static bool g_need_resched;
static uint8_t g_idle_stack[8192] __attribute__((aligned(16)));

extern struct trapframe *trap_return(struct trapframe *tf);

uint64_t time_ticks(void) { return g_ticks; }
uint64_t time_ns(void) { return g_ticks * (1000000000ULL / PROC_TICK_HZ); }

proc_t *proc_current(void) { return g_current; }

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

static __attribute__((noreturn)) void idle_loop(void) {
  for (;;) __asm__ volatile("sti; hlt; cli");
}

static proc_t *alloc_slot(void) {
  for (int i = 0; i < PROC_MAX; i++) {
    if (g_procs[i].state == P_FREE) {
      memset(&g_procs[i], 0, sizeof(proc_t));
      fpu_reset(g_procs[i].fpu);
      g_procs[i].vt_mask = 1u << VT_GRAPHICS;
      g_procs[i].pid = g_next_pid++;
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

void proc_init(void) {
  g_idle = alloc_slot();
  set_name(g_idle, "idle");
  g_idle->space = vmm_kernel_space();
  g_idle->kstack_top = (uint64_t)(g_idle_stack + sizeof(g_idle_stack));
  struct trapframe *tf = (struct trapframe *)(g_idle->kstack_top - sizeof(struct trapframe));
  memset(tf, 0, sizeof(*tf));
  tf->rip = (uint64_t)idle_loop;
  tf->cs = GDT_KCODE;
  tf->ss = GDT_KDATA;
  tf->rsp = g_idle->kstack_top;
  tf->rflags = 0x202;
  g_idle->tf = tf;
  g_idle->state = P_READY;
  g_current = g_idle;
}

static proc_t *spawn_image(const char *name, const void *image, size_t size, uint32_t caps, struct elf_info *info) {
  proc_t *p = alloc_slot();
  if (p == NULL) return NULL;
  p->space = vmm_space_create();
  p->kstack = pmm_alloc_pages_zeroed(KSTACK_PAGES);
  if (p->space == 0 || p->kstack == 0) goto fail;
  p->kstack_top = (uint64_t)phys_to_virt(p->kstack) + KSTACK_PAGES * 4096ULL;

  uint64_t flags = irq_save();
  uint64_t old = read_cr3();
  write_cr3(p->space);
  int rc = elf_load_info(image, size, info);
  write_cr3(old);
  irq_restore(flags);
  if (rc != 0) goto fail;

  for (uint64_t off = 0; off < PROC_USER_STACK_SIZE; off += 4096) {
    uint64_t pa = pmm_alloc_pages_zeroed(1);
    if (pa == 0) goto fail;
    vmm_map_in(p->space, PROC_USER_STACK_TOP - PROC_USER_STACK_SIZE + off, pa, 4096,
               VMM_READ | VMM_WRITE | VMM_USER | VMM_OWNED);
  }

  struct trapframe *tf = (struct trapframe *)(p->kstack_top - sizeof(struct trapframe));
  memset(tf, 0, sizeof(*tf));
  tf->rip = info->entry;
  tf->cs = GDT_UCODE;
  tf->ss = GDT_UDATA;
  tf->rsp = PROC_USER_STACK_TOP - 64;
  tf->rflags = 0x202;
  tf->rdi = (uint64_t)p->pid;
  p->tf = tf;
  p->caps = caps;
  p->mmap_next = PROC_MMAP_BASE;
  set_name(p, name);
  return p;

fail:
  if (p->space) vmm_space_destroy(p->space);
  if (p->kstack) pmm_free_pages(p->kstack, KSTACK_PAGES);
  p->state = P_FREE;
  return NULL;
}

int proc_spawn_elf(const char *name, const void *image, size_t size, uint32_t caps) {
  struct elf_info info;
  proc_t *p = spawn_image(name, image, size, caps, &info);
  if (p == NULL) return -1;
  p->state = P_READY;
  kprintf("[proc] spawned %s pid=%d entry=%p\n", p->name, p->pid, (void *)info.entry);
  return p->pid;
}

static bool stack_put(proc_t *p, uint64_t va, const void *data, uint64_t len) {
  const uint8_t *src = data;
  while (len > 0) {
    uint64_t phys = vmm_translate(p->space, va);
    if (phys == 0) return false;
    uint64_t chunk = 4096 - (va & 4095);
    if (chunk > len) chunk = len;
    memcpy(phys_to_virt(phys), src, chunk);
    va += chunk;
    src += chunk;
    len -= chunk;
  }
  return true;
}

static uint64_t entropy(void) {
  uint32_t lo, hi;
  __asm__ volatile("rdtsc" : "=a"(lo), "=d"(hi));
  uint64_t x = ((uint64_t)hi << 32 | lo) ^ (g_ticks * 0x9E3779B97F4A7C15ULL);
  x ^= x >> 33;
  x *= 0xFF51AFD7ED558CCDULL;
  return x ^ (x >> 29);
}

static bool setup_stack(proc_t *p, const struct spawn_args *args, const struct elf_info *info) {
  uint32_t count = args->argc + args->envc;
  uint64_t ptrs[256];
  if (count > 254 || args->len > SPAWN_BLOCK_MAX) return false;
  uint64_t sp = PROC_USER_STACK_TOP - 16;
  uint64_t off = 0;
  for (uint32_t i = 0; i < count; i++) {
    uint64_t n = 0;
    while (off + n < args->len && args->block[off + n] != 0) n++;
    if (off + n >= args->len) return false;
    sp -= n + 1;
    if (!stack_put(p, sp, args->block + off, n + 1)) return false;
    ptrs[i] = sp;
    off += n + 1;
  }
  uint64_t random[2] = {entropy(), entropy()};
  sp = (sp - 16) & ~15ULL;
  uint64_t random_at = sp;
  if (!stack_put(p, sp, random, 16)) return false;

  uint64_t auxv[] = {AT_PHDR, info->phdr, AT_PHENT, info->phent, AT_PHNUM, info->phnum,
                     AT_PAGESZ, 4096, AT_ENTRY, info->entry, AT_UID, 0, AT_EUID, 0,
                     AT_GID, 0, AT_EGID, 0, AT_SECURE, 0, AT_RANDOM, random_at, AT_NULL, 0};
  uint64_t words = 1 + args->argc + 1 + args->envc + 1 + sizeof(auxv) / 8;
  sp -= words * 8;
  sp &= ~15ULL;
  uint64_t at = sp;
  uint64_t argc = args->argc, zero = 0;
  if (!stack_put(p, at, &argc, 8)) return false;
  at += 8;
  for (uint32_t i = 0; i < args->argc; i++, at += 8) stack_put(p, at, &ptrs[i], 8);
  stack_put(p, at, &zero, 8);
  at += 8;
  for (uint32_t i = 0; i < args->envc; i++, at += 8) stack_put(p, at, &ptrs[args->argc + i], 8);
  stack_put(p, at, &zero, 8);
  at += 8;
  if (!stack_put(p, at, auxv, sizeof(auxv))) return false;
  p->tf->rsp = sp;
  return true;
}

int proc_spawn_user(const char *name, const void *image, size_t size, const struct spawn_args *args) {
  struct elf_info info;
  proc_t *parent = g_current;
  proc_t *p = spawn_image(name, image, size, 0, &info);
  if (p == NULL) return -1;
  if (!setup_stack(p, args, &info)) {
    vmm_space_destroy(p->space);
    pmm_free_pages(p->kstack, KSTACK_PAGES);
    p->state = P_FREE;
    return -2;
  }
  for (int i = 0; i < PROC_STDIO; i++) {
    int32_t fd = args->stdio ? args->stdio[i] : i;
    if (fd < 0 || fd >= PROC_FD_MAX || !parent->fds[fd].used) continue;
    p->fds[i] = parent->fds[fd];
    kfile_ref(p->fds[i].file);
  }
  p->parent = parent->pid;
  p->state = P_READY;
  return p->pid;
}

void proc_block(proc_t *p, enum proc_wait wait, uint64_t obj, uint64_t deadline) {
  p->state = P_BLOCKED;
  p->wait = wait;
  p->wait_obj = obj;
  p->deadline = deadline;
  g_need_resched = true;
}

void proc_wake(proc_t *p) {
  if (p->state != P_BLOCKED) return;
  p->state = P_READY;
  p->wait = W_NONE;
  g_need_resched = true;
}

void proc_wake_waiting(enum proc_wait wait, uint64_t obj) {
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *p = &g_procs[i];
    if (p->state == P_BLOCKED && p->wait == wait && p->wait_obj == obj) proc_wake(p);
  }
}

static void release(proc_t *p) {
  for (int i = 0; i < PROC_SHM_MAX; i++) {
    if (p->shm[i].id != 0) shm_unref(p->shm[i].id);
    p->shm[i].id = 0;
  }
  vmm_space_destroy(p->space);
  pmm_free_pages(p->kstack, KSTACK_PAGES);
  p->space = 0;
  p->kstack = 0;
  p->released = true;
  if (p->parent == 0 || proc_alive(p->parent) == NULL) p->state = P_FREE;
}

static void terminate(proc_t *p, int code) {
  if (p->parent == 0) kprintf("[proc] %s pid=%d exited code=%d\n", p->name, p->pid, code);
  p->exit_code = code;
  p->state = P_ZOMBIE;
  scheme_proc_exit(p);
  ep_proc_exit(p->pid);
  irq_proc_exit(p->pid);
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *c = &g_procs[i];
    if (c->state == P_FREE || c->parent != p->pid) continue;
    c->parent = 0;
    if (c->state == P_ZOMBIE && c->released) c->state = P_FREE;
  }
  if (p->parent != 0) proc_wake_waiting(W_CHILD, (uint64_t)p->parent);
  g_need_resched = true;
}

void proc_kill_current(int code) {
  proc_t *p = g_current;
  if (p == g_idle) panic("idle killed");
  terminate(p, code);
}

static bool is_ancestor(const proc_t *anc, const proc_t *p) {
  for (int depth = 0; p != NULL && depth < PROC_MAX; depth++) {
    if (p->parent == anc->pid) return true;
    p = p->parent > 0 ? proc_alive(p->parent) : NULL;
  }
  return false;
}

int proc_kill(int pid, int code) {
  proc_t *p = proc_alive(pid);
  if (p == NULL || p == g_idle) return -1;
  if (p != g_current && !is_ancestor(g_current, p)) return -2;
  if (p == g_current) {
    terminate(p, code);
    return 0;
  }
  terminate(p, code);
  release(p);
  return 0;
}

int64_t proc_wait_child(int pid, bool nonblock, int *code) {
  proc_t *me = g_current;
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
  proc_block(me, W_CHILD, (uint64_t)me->pid, 0);
  return -2;
}

void proc_set_fs_base(uint64_t base) {
  g_current->fs_base = base;
  wrmsr(MSR_FS_BASE, base);
}

void proc_poke(proc_t *p) {
  if (p->state == P_BLOCKED && (p->wait == W_INPUT || p->wait == W_IPC_RECV)) {
    p->poked = true;
    proc_wake(p);
  }
}

void proc_request_resched(void) { g_need_resched = true; }

void proc_tick(void) {
  g_ticks++;
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *p = &g_procs[i];
    if (p->state == P_BLOCKED && p->deadline != 0 && g_ticks >= p->deadline) proc_wake(p);
  }
  if (g_current != g_idle && ++g_current->slice >= PROC_TIMESLICE) g_need_resched = true;
  if (g_current == g_idle) g_need_resched = true;
}

static proc_t *pick_next(void) {
  int start = (int)(g_current - g_procs);
  for (int n = 1; n <= PROC_MAX; n++) {
    proc_t *p = &g_procs[(start + n) % PROC_MAX];
    if (p != g_idle && (p->state == P_READY || p->state == P_RUNNING)) return p;
  }
  return g_idle;
}

struct trapframe *proc_schedule(struct trapframe *tf) {
  g_current->tf = tf;
  if (!g_need_resched && g_current->state == P_RUNNING) return tf;
  g_need_resched = false;

  proc_t *prev = g_current;
  if (prev->state == P_RUNNING) prev->state = P_READY;
  proc_t *next = pick_next();
  if (next == g_idle && prev->state == P_READY && prev != g_idle) next = prev;

  next->state = P_RUNNING;
  next->slice = 0;
  if (prev != next) {
    fpu_save(prev->fpu);
    fpu_restore(next->fpu);
  }
  g_current = next;
  arch_set_kernel_stack(next->kstack_top);
  if ((read_cr3() & 0x000FFFFFFFFFF000ULL) != next->space) write_cr3(next->space);
  if (prev->fs_base != next->fs_base) wrmsr(MSR_FS_BASE, next->fs_base);
  if (prev->state == P_ZOMBIE && !prev->released) release(prev);
  return next->tf;
}

void proc_start(void) {
  g_need_resched = true;
  g_current->state = P_READY;
  struct trapframe *tf = proc_schedule(g_idle->tf);
  __asm__ volatile("movq %0, %%rax; jmp trap_return" : : "r"(tf) : "rax", "memory");
  __builtin_unreachable();
}
