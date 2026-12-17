#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include "kosix_impl.h"

#define MEMFD_MAX 512
#define MEMFD_MIN_RESERVE (4UL << 20)
#define PAGE 4096UL

struct memfd {
	int used;
	int fds;
	int maps;
	size_t size;
	uintptr_t base;
	size_t reserved;
};

static struct memfd g_memfds[MEMFD_MAX];
static unsigned short g_owner[KOSIX_FD_MAX];
static volatile int g_lock;

static void lock(void)
{
	while (__atomic_exchange_n(&g_lock, 1, __ATOMIC_ACQUIRE)) KS0(K_YIELD);
}

static void unlock(void)
{
	__atomic_store_n(&g_lock, 0, __ATOMIC_RELEASE);
}

static struct memfd *of(int fd)
{
	if (fd < 0 || fd >= KOSIX_FD_MAX || !g_owner[fd]) return 0;
	return &g_memfds[g_owner[fd] - 1];
}

static size_t round_up(size_t value)
{
	return (value + PAGE - 1) & ~(PAGE - 1);
}

static void release(struct memfd *m)
{
	if (m->fds || m->maps) return;
	if (m->base) KS2(K_VM_UNMAP, m->base, m->reserved);
	*m = (struct memfd){0};
}

extern char **__environ;

/* A memfd lives in this process's memory, so it cannot be shared with
 * another process. Programs that pass them on (wineserver) have a file
 * fallback; KOSIX_MEMFD=0 makes them use it. */
static int memfd_disabled(void)
{
	for (char **e = __environ; e && *e; e++)
		if (!strcmp(*e, "KOSIX_MEMFD=0")) return 1;
	return 0;
}

long __kosix_memfd_create(const char *name, unsigned flags)
{
	(void)name;
	if (memfd_disabled()) return -ENOSYS;
	if (flags & ~(MFD_CLOEXEC | MFD_ALLOW_SEALING)) return -EINVAL;
	int ends[2];
	long r = __kosix_pipe(ends, flags & MFD_CLOEXEC ? O_CLOEXEC : 0);
	if (r < 0) return r;
	__kosix_fd_closed(ends[1]);
	KS1(K_CLOSE, ends[1]);
	lock();
	for (int i = 0; i < MEMFD_MAX; i++) {
		if (g_memfds[i].used) continue;
		g_memfds[i] = (struct memfd){.used = 1, .fds = 1};
		g_owner[ends[0]] = i + 1;
		unlock();
		return ends[0];
	}
	unlock();
	__kosix_fd_closed(ends[0]);
	KS1(K_CLOSE, ends[0]);
	return -ENFILE;
}

int __kosix_is_memfd(int fd)
{
	return of(fd) != 0;
}

void __kosix_memfd_dup(int from, int to)
{
	lock();
	struct memfd *m = of(from);
	if (m && to >= 0 && to < KOSIX_FD_MAX) {
		m->fds++;
		g_owner[to] = g_owner[from];
	}
	unlock();
}

void __kosix_memfd_closed(int fd)
{
	lock();
	struct memfd *m = of(fd);
	if (m) {
		g_owner[fd] = 0;
		m->fds--;
		release(m);
	}
	unlock();
}

long __kosix_memfd_truncate(int fd, long size)
{
	if (size < 0) return -EINVAL;
	lock();
	struct memfd *m = of(fd);
	long r = 0;
	if (m->base && (size_t)size > m->reserved) r = -EFBIG;
	else m->size = size;
	unlock();
	return r;
}

long __kosix_memfd_size(int fd)
{
	lock();
	struct memfd *m = of(fd);
	long size = m ? (long)m->size : -EBADF;
	unlock();
	return size;
}

long __kosix_memfd_map(int fd, size_t length, long offset)
{
	if (offset < 0 || (offset & (PAGE - 1))) return -EINVAL;
	lock();
	struct memfd *m = of(fd);
	if (!m) {
		unlock();
		return -EBADF;
	}
	size_t end = offset + length;
	if (!m->base) {
		size_t want = round_up(end > m->size ? end : m->size);
		size_t reserved = want > MEMFD_MIN_RESERVE ? want : MEMFD_MIN_RESERVE;
		long base = KS3(K_VM_MAP, 0, reserved, PROT_READ | PROT_WRITE);
		if (base < 0) {
			unlock();
			return -ENOMEM;
		}
		m->base = base;
		m->reserved = reserved;
	}
	if (end > m->reserved) {
		unlock();
		return -ENOMEM;
	}
	m->maps++;
	uintptr_t address = m->base + offset;
	unlock();
	return address;
}

int __kosix_memfd_unmap(void *address, size_t length)
{
	(void)length;
	uintptr_t a = (uintptr_t)address;
	lock();
	for (int i = 0; i < MEMFD_MAX; i++) {
		struct memfd *m = &g_memfds[i];
		if (!m->used || !m->base || a < m->base || a >= m->base + m->reserved) continue;
		if (m->maps > 0) m->maps--;
		release(m);
		unlock();
		return 1;
	}
	unlock();
	return 0;
}
