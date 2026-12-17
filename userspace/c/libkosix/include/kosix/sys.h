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

#ifdef __cplusplus
}
#endif

#endif
