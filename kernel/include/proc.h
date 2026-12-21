#ifndef KOSIX_PROC_H
#define KOSIX_PROC_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "ipc.h"
#include "sched.h"
#include "arch.h"
#include "trapframe.h"

#define PROC_MAX 256
#define PROC_TICK_HZ 1000ULL

#define PROC_USER_STACK_TOP 0x00007FFFFFFFF000ULL
#define PROC_USER_STACK_RESERVE (8ULL << 20)
#define PROC_MMAP_BASE 0x0000100000000000ULL

enum proc_cap {
  CAP_FB = 1u << 0,
  CAP_INPUT = 1u << 1,
  CAP_BLK = 1u << 2,
  CAP_POWER = 1u << 3,
  CAP_DEV = 1u << 4,
};

#define CRED_GROUPS 16
#define CRED_NEXT_SPAWN 1u

struct cred {
  uint32_t uid;
  uint32_t gid;
  uint32_t ngroups;
  uint32_t groups[CRED_GROUPS];
};

enum proc_state { P_FREE = 0, P_READY, P_RUNNING, P_BLOCKED, P_ZOMBIE };

enum proc_wait { W_NONE = 0, W_SLEEP, W_IPC_RECV, W_IPC_REPLY, W_INPUT, W_SCHEME_RECV, W_SCHEME_REPLY, W_CHILD, W_IRQ, W_FUTEX, W_PARKED };

#define PROC_FD_MAX 256
#define PROC_STDIO 3

struct proc_fd {
  bool used;
  uint16_t file;
};

#define PROC_SHM_MAX 32

struct proc_shm {
  uint16_t id;
  uint64_t va;
  uint64_t size;
};

struct spawn_args {
  const char *block;
  uint64_t len;
  uint32_t argc;
  uint32_t envc;
  const int32_t *fds; /* child fd i gets the parent fd fds[i], -1 = none */
  uint32_t nfds;
};

typedef struct proc {
  uint8_t fpu[FPU_STATE_MAX] __attribute__((aligned(64)));
  int pid;
  enum proc_state state;
  char name[16];
  uint32_t caps;
  uint32_t vt_mask;
  uint64_t space;
  uint64_t kstack;
  uint64_t kstack_top;
  struct trapframe *tf;
  enum proc_wait wait;
  uint64_t wait_obj;
  uint64_t deadline;
  uint64_t timer_wakeups; /* times a deadline woke it (power top) */
  uint64_t mmap_next;
  bool call_pending;
  bool irq_kick; /* an MSI arrived: end the next timed scheme wait */
  bool reply_ready;
  struct ipc_msg reply;
  struct sched_entity se;
  bool kthread;
  bool idle;
  uint32_t lock_depth; /* BKL depth saved while switched out */
  int exit_code;
  int parent;
  bool released;
  bool poked;
  uint64_t fs_base;
  uint64_t gs_base; /* Wine keeps the Windows TEB here */
  struct proc *group;
  uint32_t threads;
  uint64_t exited_exec; /* CPU time of the group's finished threads */
  uint64_t clear_tid;
  uint64_t fault_entry;
  uint64_t foreign_entry;
  bool futex_woken;
  struct proc_fd fds[PROC_FD_MAX];
  struct proc_shm shm[PROC_SHM_MAX];
  struct cred cred;
  struct cred spawn_cred;
  bool spawn_cred_set;
  uint32_t spawn_caps; /* for the next spawn, a subset of caps */
  bool spawn_caps_set;
  uint64_t started;
  uint32_t sreq;
  bool sdone;
  int64_t sresult;
} proc_t;

void proc_init(void);
int proc_spawn_elf(const char *name, const void *image, size_t size, uint32_t caps);
int proc_spawn_user(const char *name, const void *image, size_t size, const struct spawn_args *args);
int proc_fork(void);
int proc_exec(const char *name, const void *image, size_t size, const struct spawn_args *args);
int proc_spawn_thread(uint64_t entry, uint64_t stack, uint64_t tls, uint64_t clear_tid);
void proc_exit_thread(int code);
int proc_futex_wake(uint64_t key, uint32_t count);
int64_t proc_wait_child(int pid, bool nonblock, int *code);
int proc_kill(int pid, int code);
bool cred_is_root(const struct cred *c);
bool cred_in_group(const struct cred *c, uint32_t gid);
int proc_set_cred(int pid, const struct cred *c, uint32_t flags);
void proc_set_fs_base(uint64_t base);
void proc_set_gs_base(uint64_t base);
void proc_poke(proc_t *p);
uint64_t proc_cpu_ns(const proc_t *leader);
proc_t *proc_current(void);
proc_t *proc_by_pid(int pid);
proc_t *proc_alive(int pid);
proc_t *proc_at(int index);
void proc_block(proc_t *p, enum proc_wait wait, uint64_t obj, uint64_t deadline);
void proc_wake(proc_t *p);
void proc_wake_waiting(enum proc_wait wait, uint64_t obj);
void proc_kill_current(int code);
void proc_tick(void);
void proc_request_resched(void);
struct trapframe *proc_schedule(struct trapframe *tf);
__attribute__((noreturn)) void proc_start(void);
proc_t *proc_create_kthread(const char *name, uint64_t entry, uint64_t arg0, uint64_t arg1);
bool proc_is_idle(const proc_t *p);
bool proc_create_idle(unsigned cpu);
__attribute__((noreturn)) void proc_ap_start(void);

void time_init(void);
uint64_t time_ticks(void);
uint64_t time_ns(void);

#endif
