#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include "kosix_impl.h"

#define EPOLL_SLICE_NS 4000000ULL

struct watch {
	int fd;
	uint32_t events;
	uint64_t data;
	uint32_t reported;
	uint32_t epoch;
	int disabled;
};

struct epoll_set {
	int used;
	int partner;
	int count;
	int cap;
	struct watch *watches;
};

struct eventfd {
	int used;
	int writer;
	int semaphore;
	uint64_t count;
};

static struct epoll_set g_sets[KOSIX_FD_MAX];
static struct eventfd g_events[KOSIX_FD_MAX];
static uint32_t g_epoch[KOSIX_FD_MAX];
static int g_alias[KOSIX_FD_MAX];
static volatile int g_lock;

static void lock(void)
{
	while (__atomic_exchange_n(&g_lock, 1, __ATOMIC_ACQUIRE)) KS0(K_YIELD);
}

static void unlock(void)
{
	__atomic_store_n(&g_lock, 0, __ATOMIC_RELEASE);
}

static int valid(int fd)
{
	return fd >= 0 && fd < KOSIX_FD_MAX;
}

static int owner(int epfd)
{
	return g_alias[epfd] ? g_alias[epfd] - 1 : epfd;
}

void __kosix_epoll_dup(int from, int to)
{
	if (!valid(from) || !valid(to)) return;
	lock();
	int root = owner(from);
	if (g_sets[root].used) g_alias[to] = root + 1;
	unlock();
}

void __kosix_note_drained(int fd)
{
	if (valid(fd)) __atomic_add_fetch(&g_epoch[fd], 1, __ATOMIC_RELAXED);
}

long __kosix_epoll_create(int flags)
{
	int ends[2];
	long r = __kosix_pipe(ends, flags & EPOLL_CLOEXEC ? O_CLOEXEC : 0);
	if (r < 0) return r;
	if (!valid(ends[0])) return -EMFILE;
	lock();
	g_sets[ends[0]] = (struct epoll_set){.used = 1, .partner = ends[1]};
	unlock();
	return ends[0];
}

static struct watch *find(struct epoll_set *set, int fd)
{
	for (int i = 0; i < set->count; i++)
		if (set->watches[i].fd == fd) return &set->watches[i];
	return 0;
}

long __kosix_epoll_ctl(int epfd, int op, int fd, struct epoll_event *ev)
{
	if (!valid(epfd)) return -EBADF;
	epfd = owner(epfd);
	if (!g_sets[epfd].used) return -EBADF;
	if (!valid(fd) || fd == epfd) return -EINVAL;
	lock();
	struct epoll_set *set = &g_sets[epfd];
	struct watch *w = find(set, fd);
	long r = 0;
	switch (op) {
	case EPOLL_CTL_ADD:
		if (w) { r = -EEXIST; break; }
		if (set->count == set->cap) {
			int cap = set->cap ? set->cap * 2 : 16;
			struct watch *grown = realloc(set->watches, cap * sizeof *grown);
			if (!grown) { r = -ENOMEM; break; }
			set->watches = grown;
			set->cap = cap;
		}
		set->watches[set->count++] = (struct watch){fd, ev->events, ev->data.u64, 0, g_epoch[fd], 0};
		break;
	case EPOLL_CTL_MOD:
		if (!w) { r = -ENOENT; break; }
		*w = (struct watch){fd, ev->events, ev->data.u64, 0, g_epoch[fd], 0};
		break;
	case EPOLL_CTL_DEL:
		if (!w) { r = -ENOENT; break; }
		*w = set->watches[--set->count];
		break;
	default:
		r = -EINVAL;
	}
	unlock();
	return r;
}

static uint32_t to_epoll(short revents)
{
	uint32_t ev = 0;
	if (revents & POLLIN) ev |= EPOLLIN;
	if (revents & POLLOUT) ev |= EPOLLOUT;
	if (revents & POLLPRI) ev |= EPOLLPRI;
	if (revents & POLLERR) ev |= EPOLLERR;
	if (revents & POLLHUP) ev |= EPOLLHUP | EPOLLRDHUP;
	return ev;
}

static short to_poll(uint32_t events)
{
	short ev = 0;
	if (events & EPOLLIN) ev |= POLLIN;
	if (events & EPOLLOUT) ev |= POLLOUT;
	if (events & EPOLLPRI) ev |= POLLPRI;
	return ev;
}

static int collect(int epfd, struct epoll_event *out, int max)
{
	struct pollfd probe;
	int found = 0;
	lock();
	struct epoll_set *set = &g_sets[epfd];
	for (int i = 0; i < set->count && found < max; i++) {
		if (set->watches[i].disabled) continue;
		int fd = set->watches[i].fd;
		probe = (struct pollfd){fd, to_poll(set->watches[i].events), 0};
		unlock();
		__kosix_poll(&probe, 1, 0);
		lock();
		/* other threads may have added, removed or reallocated watches meanwhile */
		if (i >= set->count || set->watches[i].fd != fd) continue;
		struct watch *w = &set->watches[i];
		uint32_t ready = to_epoll(probe.revents) & (w->events | EPOLLERR | EPOLLHUP);
		if (probe.revents & POLLNVAL) ready = 0;
		uint32_t report = ready;
		if (w->events & EPOLLET) {
			uint32_t epoch = g_epoch[fd];
			if (epoch != w->epoch) {
				w->epoch = epoch;
				w->reported = 0;
			}
			report = ready & ~w->reported;
			w->reported = ready;
		}
		if (!report) continue;
		out[found++] = (struct epoll_event){.events = report, .data.u64 = w->data};
		if (w->events & EPOLLONESHOT) w->disabled = 1;
	}
	unlock();
	return found;
}

long __kosix_epoll_wait(int epfd, struct epoll_event *out, int max, long timeout_ms)
{
	if (!valid(epfd)) return -EBADF;
	epfd = owner(epfd);
	if (!g_sets[epfd].used) return -EBADF;
	if (max <= 0) return -EINVAL;
	uint64_t start = KS0(K_TIME_NS);
	uint64_t limit = timeout_ms < 0 ? UINT64_MAX : (uint64_t)timeout_ms * 1000000ULL;
	for (;;) {
		int found = collect(epfd, out, max);
		if (found) return found;
		uint64_t spent = KS0(K_TIME_NS) - start;
		if (spent >= limit) return 0;
		uint64_t left = limit - spent;
		KS1(K_SLEEP_NS, left < EPOLL_SLICE_NS ? left : EPOLL_SLICE_NS);
	}
}

long __kosix_eventfd(unsigned initial, int flags)
{
	int ends[2];
	int fl = (flags & EFD_CLOEXEC ? O_CLOEXEC : 0) | (flags & EFD_NONBLOCK ? O_NONBLOCK : 0);
	long r = __kosix_pipe(ends, fl);
	if (r < 0) return r;
	if (!valid(ends[0])) return -EMFILE;
	lock();
	g_events[ends[0]] = (struct eventfd){1, ends[1], flags & EFD_SEMAPHORE, 0};
	unlock();
	if (initial) {
		uint64_t v = initial;
		__kosix_eventfd_write(ends[0], &v, sizeof v);
	}
	return ends[0];
}

int __kosix_is_eventfd(int fd)
{
	return valid(fd) && g_events[fd].used;
}

long __kosix_eventfd_write(int fd, const void *buf, unsigned long len)
{
	if (len < 8) return -EINVAL;
	uint64_t add;
	memcpy(&add, buf, 8);
	if (add == UINT64_MAX) return -EINVAL;
	struct eventfd *e = &g_events[fd];
	uint64_t before = __atomic_fetch_add(&e->count, add, __ATOMIC_ACQ_REL);
	if (add) __kosix_note_drained(fd);
	if (before == 0 && add) {
		char token = 1;
		KS3(K_WRITE, e->writer, &token, 1);
	}
	return 8;
}

long __kosix_eventfd_read(int fd, void *buf, unsigned long len)
{
	if (len < 8) return -EINVAL;
	struct eventfd *e = &g_events[fd];
	for (;;) {
		if (__kosix_would_block(fd, POLLIN)) {
			__kosix_note_drained(fd);
			return -EAGAIN;
		}
		char token;
		long r = KS3(K_READ, fd, &token, 1);
		if (r < 0) return __kosix_errno(r, 1);
		uint64_t value;
		if (e->semaphore) {
			value = 1;
			uint64_t left = __atomic_sub_fetch(&e->count, 1, __ATOMIC_ACQ_REL);
			if (left) KS3(K_WRITE, e->writer, &token, 1);
		} else {
			value = __atomic_exchange_n(&e->count, 0, __ATOMIC_ACQ_REL);
		}
		if (!value) continue;
		memcpy(buf, &value, 8);
		return 8;
	}
}

void __kosix_epoll_closed(int fd)
{
	if (!valid(fd)) return;
	int partner = -1;
	lock();
	int heir = -1;
	if (g_alias[fd]) {
		g_alias[fd] = 0;
	} else if (g_sets[fd].used) {
		for (int i = 0; i < KOSIX_FD_MAX; i++) {
			if (g_alias[i] != fd + 1) continue;
			if (heir < 0) {
				heir = i;
				g_alias[i] = 0;
			} else {
				g_alias[i] = heir + 1;
			}
		}
	}
	if (heir >= 0) {
		g_sets[heir] = g_sets[fd];
		g_sets[fd] = (struct epoll_set){0};
	} else if (g_sets[fd].used) {
		partner = g_sets[fd].partner;
		free(g_sets[fd].watches);
		g_sets[fd] = (struct epoll_set){0};
	}
	if (g_events[fd].used) {
		partner = g_events[fd].writer;
		g_events[fd] = (struct eventfd){0};
	}
	for (int i = 0; i < KOSIX_FD_MAX; i++) {
		struct epoll_set *set = &g_sets[i];
		if (!set->used) continue;
		struct watch *w = find(set, fd);
		if (w) *w = set->watches[--set->count];
	}
	unlock();
	if (partner >= 0) {
		__kosix_fd_closed(partner);
		KS1(K_CLOSE, partner);
	}
}
