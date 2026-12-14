#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include "kosix_impl.h"

#define PACKET_FDS_MAX 64

struct frame {
	uint32_t length;
	uint32_t fds;
};

struct pair {
	volatile int send[2];
	volatile int recv[2];
	int refs;
};

struct endpoint {
	struct pair *pair;
	int side;
};

static struct endpoint g_ends[KOSIX_FD_MAX];
static volatile int g_table_lock;

static void lock(volatile int *l)
{
	while (__atomic_exchange_n(l, 1, __ATOMIC_ACQUIRE)) KS0(K_YIELD);
}

static void unlock(volatile int *l)
{
	__atomic_store_n(l, 0, __ATOMIC_RELEASE);
}

static int valid(int fd)
{
	return fd >= 0 && fd < KOSIX_FD_MAX;
}

static void release(struct endpoint *e)
{
	struct pair *pair = e->pair;
	e->pair = 0;
	if (pair && --pair->refs == 0) free(pair);
}

void __kosix_packet_mark(int a, int b, long pipe)
{
	(void)pipe;
	if (!valid(a) || !valid(b)) return;
	struct pair *pair = calloc(1, sizeof *pair);
	if (!pair) return;
	pair->refs = 2;
	lock(&g_table_lock);
	release(&g_ends[a]);
	release(&g_ends[b]);
	g_ends[a] = (struct endpoint){pair, 0};
	g_ends[b] = (struct endpoint){pair, 1};
	unlock(&g_table_lock);
}

int __kosix_is_packet(int fd)
{
	return valid(fd) && g_ends[fd].pair;
}

void __kosix_packet_dup(int from, int to)
{
	if (!valid(from) || !valid(to) || from == to) return;
	lock(&g_table_lock);
	release(&g_ends[to]);
	if (g_ends[from].pair) {
		g_ends[to] = g_ends[from];
		g_ends[to].pair->refs++;
	}
	unlock(&g_table_lock);
}

void __kosix_packet_closed(int fd)
{
	if (!valid(fd)) return;
	lock(&g_table_lock);
	release(&g_ends[fd]);
	unlock(&g_table_lock);
}

static struct pair *hold(int fd, int *side)
{
	lock(&g_table_lock);
	struct pair *pair = g_ends[fd].pair;
	*side = g_ends[fd].side;
	if (pair) pair->refs++;
	unlock(&g_table_lock);
	return pair;
}

static void drop(struct pair *pair)
{
	lock(&g_table_lock);
	if (--pair->refs == 0) free(pair);
	unlock(&g_table_lock);
}

static long write_all(int fd, const char *data, size_t length)
{
	size_t done = 0;
	while (done < length) {
		long r = KS3(K_WRITE, fd, data + done, length - done);
		if (r < 0) return done ? (long)done : -EPIPE;
		if (r == 0) KS0(K_YIELD);
		done += r;
	}
	return done;
}

static long read_all(int fd, char *data, size_t length)
{
	size_t done = 0;
	while (done < length) {
		long r = KS3(K_READ, fd, data + done, length - done);
		if (r <= 0) return done ? -EIO : r;
		done += r;
	}
	return done;
}

static int passed_fds(const struct msghdr *msg, int *out)
{
	int count = 0;
	if (!msg || !msg->msg_control) return 0;
	for (struct cmsghdr *c = CMSG_FIRSTHDR((struct msghdr *)msg); c; c = CMSG_NXTHDR((struct msghdr *)msg, c)) {
		if (c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS) continue;
		int n = (c->cmsg_len - CMSG_LEN(0)) / sizeof(int);
		const int *fds = (const int *)CMSG_DATA(c);
		for (int i = 0; i < n && count < PACKET_FDS_MAX; i++) out[count++] = fds[i];
	}
	return count;
}

long __kosix_packet_send(int fd, const struct msghdr *msg)
{
	int fds[PACKET_FDS_MAX];
	int count = passed_fds(msg, fds);
	size_t length = 0;
	for (size_t i = 0; i < msg->msg_iovlen; i++) length += msg->msg_iov[i].iov_len;
	size_t header = sizeof(struct frame) + count * sizeof(int);
	char *buffer = malloc(header + length);
	if (!buffer) return -ENOMEM;
	struct frame frame = {length, count};
	memcpy(buffer, &frame, sizeof frame);
	int *owned = (int *)(buffer + sizeof frame);
	for (int i = 0; i < count; i++) {
		long copy = KS3(K_DUP, fds[i], -1L, 0);
		if (copy < 0) {
			while (i--) KS1(K_CLOSE, owned[i]);
			free(buffer);
			return -EMFILE;
		}
		__kosix_fd_dup(fds[i], copy);
		owned[i] = copy;
	}
	char *at = buffer + header;
	for (size_t i = 0; i < msg->msg_iovlen; i++) {
		memcpy(at, msg->msg_iov[i].iov_base, msg->msg_iov[i].iov_len);
		at += msg->msg_iov[i].iov_len;
	}
	int side;
	struct pair *pair = hold(fd, &side);
	if (!pair) {
		free(buffer);
		return -EBADF;
	}
	lock(&pair->send[side]);
	long r = write_all(fd, buffer, header + length);
	unlock(&pair->send[side]);
	drop(pair);
	free(buffer);
	if (r < 0) {
		for (int i = 0; i < count; i++) {
			__kosix_fd_closed(owned[i]);
			KS1(K_CLOSE, owned[i]);
		}
		return r;
	}
	return length;
}

static void deliver_fds(struct msghdr *msg, const int *fds, int count, int cloexec)
{
	size_t room = msg->msg_control ? msg->msg_controllen : 0;
	int fit = room >= CMSG_LEN(0) ? (int)((room - CMSG_LEN(0)) / sizeof(int)) : 0;
	if (fit > count) fit = count;
	for (int i = fit; i < count; i++) {
		__kosix_fd_closed(fds[i]);
		KS1(K_CLOSE, fds[i]);
	}
	if (fit < count) msg->msg_flags |= MSG_CTRUNC;
	if (fit == 0) {
		msg->msg_controllen = 0;
		return;
	}
	struct cmsghdr *c = (struct cmsghdr *)msg->msg_control;
	c->cmsg_level = SOL_SOCKET;
	c->cmsg_type = SCM_RIGHTS;
	c->cmsg_len = CMSG_LEN(fit * sizeof(int));
	memcpy(CMSG_DATA(c), fds, fit * sizeof(int));
	for (int i = 0; i < fit; i++) __kosix_set_cloexec(fds[i], cloexec);
	msg->msg_controllen = CMSG_SPACE(fit * sizeof(int));
}

long __kosix_packet_recv(int fd, struct msghdr *msg, int flags)
{
	int nonblock = (flags & MSG_DONTWAIT) || __kosix_is_nonblock(fd);
	int side;
	struct pair *pair = hold(fd, &side);
	if (!pair) return -EBADF;
	volatile int *l = &pair->recv[side];
	lock(l);
	long r;
	struct frame frame;
	int fds[PACKET_FDS_MAX];
	int count = 0;
	char *data = 0;
	if (nonblock && __kosix_would_block(fd, POLLIN)) {
		r = -EAGAIN;
	} else if ((r = read_all(fd, (char *)&frame, sizeof frame)) > 0) {
		count = frame.fds < PACKET_FDS_MAX ? (int)frame.fds : PACKET_FDS_MAX;
		data = malloc(frame.length ? frame.length : 1);
		if (!data || (count && read_all(fd, (char *)fds, count * sizeof(int)) < 0) || read_all(fd, data, frame.length) < (long)frame.length) r = -EIO;
	}
	unlock(l);
	drop(pair);
	if (r <= 0) {
		free(data);
		msg->msg_controllen = 0;
		return r;
	}
	msg->msg_flags = 0;
	size_t copied = 0;
	for (size_t i = 0; i < msg->msg_iovlen && copied < frame.length; i++) {
		size_t n = msg->msg_iov[i].iov_len;
		if (n > frame.length - copied) n = frame.length - copied;
		memcpy(msg->msg_iov[i].iov_base, data + copied, n);
		copied += n;
	}
	free(data);
	if (copied < frame.length) msg->msg_flags |= MSG_TRUNC;
	deliver_fds(msg, fds, count, (flags & MSG_CMSG_CLOEXEC) != 0);
	return copied;
}

long __kosix_packet_write(int fd, const void *data, size_t length)
{
	struct iovec iov = {(void *)data, length};
	struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1};
	return __kosix_packet_send(fd, &msg);
}

long __kosix_packet_read(int fd, void *data, size_t length, int flags)
{
	struct iovec iov = {data, length};
	struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1};
	return __kosix_packet_recv(fd, &msg, flags);
}
