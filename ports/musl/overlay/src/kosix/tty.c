#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <string.h>
#include <sys/select.h>
#include <sys/ioctl.h>
#include "kosix_impl.h"

#define KERNEL_TERMIOS 36

static long call(int fd, unsigned long req, void *arg, size_t len)
{
	long r = KS4(K_FCALL, fd, req, arg, len);
	if (r == -2 || r == -1) return -ENOTTY;
	return __kosix_errno(r, 1);
}

static int is_tty(int fd)
{
	char t[KERNEL_TERMIOS];
	return call(fd, TCGETS, t, sizeof t) >= 0;
}

long __kosix_ioctl(int fd, unsigned long req, void *arg)
{
	switch (req) {
	case TCGETS:
	case TCSETS:
	case TCSETSW:
	case TCSETSF:
		return call(fd, req, arg, KERNEL_TERMIOS);
	case TIOCGWINSZ:
		return call(fd, req, arg, sizeof(struct winsize));
	case FIONREAD:
		return call(fd, req, arg, sizeof(int));
	case FIONBIO:
		__kosix_set_nonblock(fd, *(int *)arg);
		return 0;
	case FIOCLEX:
	case FIONCLEX:
		return 0;
	case TIOCSWINSZ:
	case TIOCSPGRP:
	case TIOCSCTTY:
	case TIOCNOTTY:
	case TCFLSH:
	case TCXONC:
	case TCSBRK:
		return is_tty(fd) ? 0 : -ENOTTY;
	case TIOCGPGRP:
	case TIOCGSID:
		if (!is_tty(fd)) return -ENOTTY;
		*(int *)arg = KS0(K_GETPID);
		return 0;
	default:
		return -ENOTTY;
	}
}

static int poll_one(int fd, int events, int timeout_ms)
{
	if (fd < 0) return 0;
	struct kosix_poll p = {events, timeout_ms};
	long r = KS4(K_FCALL, fd, KCALL_POLL, &p, sizeof p);
	if (r == -5 || r == -28) return POLLNVAL;
	if (r < 0) return events & (POLLIN | POLLOUT | POLLRDNORM | POLLWRNORM);
	return r & (events | POLLERR | POLLHUP);
}

static int poll_pass(struct pollfd *fds, unsigned long n, int timeout_ms)
{
	int ready = 0;
	for (unsigned long i = 0; i < n; i++) {
		fds[i].revents = poll_one(fds[i].fd, fds[i].events, timeout_ms);
		if (fds[i].revents) ready++;
	}
	return ready;
}

static uint64_t now_ms(void)
{
	return (uint64_t)KS0(K_TIME_NS) / 1000000ULL;
}

long __kosix_poll(void *ptr, unsigned long n, long timeout_ms)
{
	struct pollfd *fds = ptr;
	if (n == 0) {
		if (timeout_ms > 0) KS1(K_SLEEP_NS, timeout_ms * 1000000ULL);
		return 0;
	}
	if (n == 1) return poll_pass(fds, 1, timeout_ms < 0 ? -1 : timeout_ms);
	uint64_t deadline = timeout_ms < 0 ? UINT64_MAX : now_ms() + timeout_ms;
	for (;;) {
		int ready = poll_pass(fds, n, 0);
		if (ready || now_ms() >= deadline) return ready;
		KS1(K_SLEEP_NS, 5000000ULL);
	}
}

long __kosix_select(int n, void *rptr, void *wptr, void *eptr, long timeout_ms)
{
	fd_set *rfds = rptr, *wfds = wptr, *efds = eptr;
	struct pollfd fds[FD_SETSIZE];
	unsigned long cnt = 0;
	if (n > FD_SETSIZE) n = FD_SETSIZE;
	for (int fd = 0; fd < n; fd++) {
		short ev = 0;
		if (rfds && FD_ISSET(fd, rfds)) ev |= POLLIN;
		if (wfds && FD_ISSET(fd, wfds)) ev |= POLLOUT;
		if (efds && FD_ISSET(fd, efds)) ev |= POLLPRI;
		if (ev) fds[cnt++] = (struct pollfd){fd, ev, 0};
	}
	long r = __kosix_poll(fds, cnt, timeout_ms);
	if (r < 0) return r;
	if (rfds) FD_ZERO(rfds);
	if (wfds) FD_ZERO(wfds);
	if (efds) FD_ZERO(efds);
	long total = 0;
	for (unsigned long i = 0; i < cnt; i++) {
		if (fds[i].revents & POLLNVAL) return -EBADF;
		if (rfds && (fds[i].revents & (POLLIN | POLLHUP | POLLERR))) FD_SET(fds[i].fd, rfds), total++;
		if (wfds && (fds[i].revents & POLLOUT)) FD_SET(fds[i].fd, wfds), total++;
		if (efds && (fds[i].revents & POLLPRI)) FD_SET(fds[i].fd, efds), total++;
	}
	return total;
}
