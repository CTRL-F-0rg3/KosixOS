#ifndef KOSIX_SYS_H
#define KOSIX_SYS_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum kx_syscall {
	KX_SYS_GETPID = 3,
	KX_SYS_GETTID = 4,
	KX_SYS_SLEEP_NS = 5,
	KX_SYS_TIME_NS = 6,
	KX_SYS_EP_CREATE = 15,
	KX_SYS_EP_DESTROY = 16,
	KX_SYS_IPC_SEND = 17,
	KX_SYS_IPC_RECV = 18,
	KX_SYS_IPC_CALL = 19,
	KX_SYS_IPC_REPLY = 20,
	KX_SYS_SHM_CREATE = 26,
	KX_SYS_SHM_MAP = 27,
	KX_SYS_SHM_UNMAP = 28,
	KX_SYS_EP_LOOKUP = 32,
	KX_SYS_SYSINFO = 39,
	KX_SYS_PROC_INFO = 43,
};

enum kx_proc_state {
	KX_PROC_READY = 1,
	KX_PROC_RUNNING = 2,
	KX_PROC_WAITING = 3,
	KX_PROC_ZOMBIE = 4,
};

struct kx_proc_info {
	uint64_t pid;
	uint64_t state;
	uint64_t caps;
	char name[16];
	uint64_t parent;
	uint32_t uid;
	uint32_t gid;
	uint64_t threads;
	uint64_t cpu_ns;
	uint64_t started_ns; /* since boot */
	int64_t nice;
};

struct kx_sysinfo {
	uint64_t mem_total;
	uint64_t mem_free;
	uint64_t uptime_ns;
	uint64_t procs;
	uint64_t cpus;
	char version[48];
};

static inline long kx_syscall(long n, long a0, long a1, long a2, long a3)
{
	long ret;
	register long r10 __asm__("r10") = a3;
	__asm__ volatile("syscall"
			 : "=a"(ret)
			 : "a"(n), "D"(a0), "S"(a1), "d"(a2), "r"(r10)
			 : "rcx", "r11", "memory");
	return ret;
}

static inline uint64_t kx_time_ms(void)
{
	return (uint64_t)kx_syscall(KX_SYS_TIME_NS, 0, 0, 0, 0) / 1000000u;
}

static inline void kx_sleep_ms(uint64_t ms)
{
	kx_syscall(KX_SYS_SLEEP_NS, (long)(ms * 1000000u), 0, 0, 0);
}

static inline long kx_pid(void)
{
	return kx_syscall(KX_SYS_GETPID, 0, 0, 0, 0);
}

/* IPC messages carry the sending thread's id, not the process id. */
static inline long kx_tid(void)
{
	return kx_syscall(KX_SYS_GETTID, 0, 0, 0, 0);
}

/*
 * Fills `out` with the first process at or after `cursor` and returns the
 * cursor for the next call; 0 means there are no more processes. Start
 * with cursor 0.
 */
static inline long kx_proc_info(long cursor, struct kx_proc_info *out)
{
	long r = kx_syscall(KX_SYS_PROC_INFO, cursor, (long)out, 0, 0);
	return r > 0 ? r : 0;
}

static inline void kx_sysinfo(struct kx_sysinfo *out)
{
	kx_syscall(KX_SYS_SYSINFO, (long)out, 0, 0, 0);
}

#ifdef __cplusplus
}
#endif

#endif
