#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/socket.h>
#include "kosix_impl.h"

#define KCALL_PIPE_ID 0x5049

#define FLAG_NONBLOCK 1
#define FLAG_CLOEXEC 2

static unsigned char g_flags[KOSIX_FD_MAX];

static int valid(int fd)
{
	return fd >= 0 && fd < KOSIX_FD_MAX;
}

static void set_flag(int fd, unsigned char flag, int on)
{
	if (!valid(fd)) return;
	if (on) g_flags[fd] |= flag;
	else g_flags[fd] &= ~flag;
}

void __kosix_set_nonblock(int fd, int on)
{
	set_flag(fd, FLAG_NONBLOCK, on);
}

int __kosix_is_nonblock(int fd)
{
	return valid(fd) && (g_flags[fd] & FLAG_NONBLOCK);
}

void __kosix_set_cloexec(int fd, int on)
{
	set_flag(fd, FLAG_CLOEXEC, on);
}

int __kosix_is_cloexec(int fd)
{
	return valid(fd) && (g_flags[fd] & FLAG_CLOEXEC);
}

void __kosix_inherited_fds(int fds[KOSIX_FD_MAX])
{
	for (int fd = 0; fd < KOSIX_FD_MAX; fd++) fds[fd] = g_flags[fd] & FLAG_CLOEXEC ? -1 : fd;
}

void __kosix_close_on_exec(void)
{
	for (int fd = 0; fd < KOSIX_FD_MAX; fd++) {
		if (!(g_flags[fd] & FLAG_CLOEXEC)) continue;
		KS1(K_CLOSE, fd);
		__kosix_fd_closed(fd);
	}
}

int __kosix_would_block(int fd, int events)
{
	if (!__kosix_is_nonblock(fd)) return 0;
	struct kosix_poll p = {events, 0};
	long r = KS4(K_FCALL, fd, KCALL_POLL, &p, sizeof p);
	if (r < 0) return 0;
	return (r & (events | POLLHUP | POLLERR)) == 0;
}

static void write_number(char *out, long value)
{
	char digits[24];
	int n = 0;
	do {
		digits[n++] = '0' + value % 10;
		value /= 10;
	} while (value > 0);
	while (n > 0) *out++ = digits[--n];
	*out = 0;
}

static long open_end(long id, const char *kind)
{
	char path[48] = "pipe:/";
	write_number(path + 6, id);
	char *end = path;
	while (*end) end++;
	*end++ = '/';
	while (*kind) *end++ = *kind++;
	*end = 0;
	return __kosix_open(AT_FDCWD, path, O_RDWR);
}

static void set_flags(long fd, int flags)
{
	__kosix_set_nonblock(fd, flags & O_NONBLOCK);
	__kosix_set_cloexec(fd, flags & O_CLOEXEC);
}

static long open_two(const char *first, const char *second, int fds[2], int flags)
{
	long a = __kosix_open(AT_FDCWD, first, O_RDWR);
	if (a < 0) return a == -ENOENT ? -ENFILE : a;
	long id = KS4(K_FCALL, a, KCALL_PIPE_ID, 0, 0);
	long b = id > 0 ? open_end(id, second) : -ENFILE;
	if (b < 0) {
		KS1(K_CLOSE, a);
		__kosix_fd_closed(a);
		return b;
	}
	set_flags(a, flags);
	set_flags(b, flags);
	fds[0] = a;
	fds[1] = b;
	return 0;
}

long __kosix_pipe(int fds[2], int flags)
{
	return open_two("pipe:/new", "write", fds, flags);
}

long __kosix_socketpair(int domain, int type, int fds[2])
{
	if (domain != AF_UNIX) return -EAFNOSUPPORT;
	int flags = (type & SOCK_NONBLOCK ? O_NONBLOCK : 0) | (type & SOCK_CLOEXEC ? O_CLOEXEC : 0);
	long r = open_two("pipe:/pair", "peer", fds, flags);
	int kind = type & ~(SOCK_NONBLOCK | SOCK_CLOEXEC);
	if (r == 0 && (kind == SOCK_SEQPACKET || kind == SOCK_DGRAM))
		__kosix_packet_mark(fds[0], fds[1], KS4(K_FCALL, fds[0], KCALL_PIPE_ID, 0, 0));
	return r;
}
