#ifndef KOSIX_PROC_H
#define KOSIX_PROC_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "ipc.h"
#include "trapframe.h"

#define PROC_MAX 32
#define PROC_TICK_HZ 1000ULL
#define PROC_TIMESLICE 10ULL

#define PROC_USER_STACK_TOP 0x00007FFFFFFFF000ULL
#define PROC_USER_STACK_SIZE (1ULL << 20)
#define PROC_MMAP_BASE 0x0000100000000000ULL

enum proc_cap {
  CAP_FB = 1u << 0,
  CAP_INPUT = 1u << 1,
  CAP_BLK = 1u << 2,
  CAP_POWER = 1u << 3,
  CAP_DEV = 1u << 4,
};

enum proc_state { P_FREE = 0, P_READY, P_RUNNING, P_BLOCKED, P_ZOMBIE };

enum proc_wait { W_NONE = 0, W_SLEEP, W_IPC_RECV, W_IPC_REPLY, W_INPUT, W_SCHEME_RECV, W_SCHEME_REPLY, W_CHILD, W_IRQ };

#define PROC_FD_MAX 64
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
  const int32_t *stdio;
};

typedef struct proc {
  uint8_t fpu[512] __attribute__((aligned(16)));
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
  uint64_t mmap_next;
  bool call_pending;
  bool reply_ready;
  struct ipc_msg reply;
  uint64_t slice;
  int exit_code;
  int parent;
  bool released;
  bool poked;
  uint64_t fs_base;
  struct proc_fd fds[PROC_FD_MAX];
  struct proc_shm shm[PROC_SHM_MAX];
  uint32_t sreq;
  bool sdone;
  int64_t sresult;
} proc_t;

void proc_init(void);
int proc_spawn_elf(const char *name, const void *image, size_t size, uint32_t caps);
int proc_spawn_user(const char *name, const void *image, size_t size, const struct spawn_args *args);
int64_t proc_wait_child(int pid, bool nonblock, int *code);
int proc_kill(int pid, int code);
void proc_set_fs_base(uint64_t base);
void proc_poke(proc_t *p);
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

uint64_t time_ticks(void);
uint64_t time_ns(void);

#endif
