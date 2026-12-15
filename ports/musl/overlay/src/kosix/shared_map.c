#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include "lock.h"
#include "kosix_impl.h"

#define SHARED_MAX 64

struct shared_map {
	uintptr_t start;
	size_t length;
	long fd;
	long offset;
};

static struct shared_map g_maps[SHARED_MAX];
static volatile int g_lock[1];

static int overlaps(const struct shared_map *m, uintptr_t start, size_t length)
{
	return m->length && m->start < start + length && start < m->start + m->length;
}

static void write_back(const struct shared_map *m)
{
	long saved = KS3(K_SEEK, m->fd, 0, 1);
	KS3(K_SEEK, m->fd, m->offset, 0);
	size_t done = 0;
	while (done < m->length) {
		long r = KS3(K_WRITE, m->fd, m->start + done, m->length - done);
		if (r <= 0) break;
		done += r;
	}
	KS3(K_SEEK, m->fd, saved, 0);
}

int __kosix_shared_remember(void *start, size_t length, int fd, long offset)
{
	long own = KS3(K_DUP, fd, -1L, 0);
	if (own < 0) return -EMFILE;
	LOCK(g_lock);
	for (int i = 0; i < SHARED_MAX; i++) {
		if (g_maps[i].length) continue;
		g_maps[i] = (struct shared_map){(uintptr_t)start, length, own, offset};
		UNLOCK(g_lock);
		return 0;
	}
	UNLOCK(g_lock);
	KS1(K_CLOSE, own);
	return -ENOMEM;
}

void __kosix_shared_sync(void *start, size_t length, int forget)
{
	LOCK(g_lock);
	for (int i = 0; i < SHARED_MAX; i++) {
		struct shared_map *m = &g_maps[i];
		if (!overlaps(m, (uintptr_t)start, length)) continue;
		write_back(m);
		if (forget) {
			KS1(K_CLOSE, m->fd);
			m->length = 0;
		}
	}
	UNLOCK(g_lock);
}
