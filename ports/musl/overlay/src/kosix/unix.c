#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include "kosix_impl.h"

/* AF_UNIX stream sockets on top of piped: a connection is a socket pair,
 * a bound name lives in piped and as an empty marker file (so stat and
 * lstat see a socket). Files sent with SCM_RIGHTS travel as kernel
 * parcel tokens next to the data, also between processes. */

#define KCALL_PIPE_ID 0x5049
#define CALL_UNIX_BIND 0x5501
#define CALL_UNIX_LISTEN 0x5502
#define CALL_UNIX_ACCEPT 0x5503
#define CALL_UNIX_CONNECT 0x5504
#define CALL_SENDMSG 0x5505
#define CALL_RECVMSG 0x5506
#define FDS_MAX 64

long __kosix_fd_park(int fd)
{
	return KS2(K_FD_PASS, 0, fd);
}

long __kosix_fd_claim(long token)
{
	return KS2(K_FD_PASS, 1, token);
}

int __kosix_is_pipe(int fd)
{
	return KS4(K_FCALL, fd, KCALL_PIPE_ID, 0, 0) >= 0 || KS4(K_FCALL, fd, CALL_UNIX_LISTEN, 0, 0) >= 0;
}

long __kosix_unix_socket(int type)
{
	int kind = type & ~(SOCK_NONBLOCK | SOCK_CLOEXEC);
	if (kind != SOCK_STREAM && kind != SOCK_SEQPACKET) return -EPROTONOSUPPORT;
	long fd = __kosix_open(AT_FDCWD, "pipe:/socket", O_RDWR);
	if (fd < 0) return fd;
	__kosix_set_nonblock(fd, type & SOCK_NONBLOCK);
	__kosix_set_cloexec(fd, type & SOCK_CLOEXEC);
	return fd;
}

/* The absolute path in `out` (file:/… form, what piped keys names by). */
static long name_of(const struct sockaddr *sa, unsigned len, char *out, size_t cap)
{
	if (!sa || len <= offsetof(struct sockaddr_un, sun_path) || sa->sa_family != AF_UNIX) return -EINVAL;
	const struct sockaddr_un *un = (const struct sockaddr_un *)sa;
	size_t n = len - offsetof(struct sockaddr_un, sun_path);
	if (n > sizeof un->sun_path) n = sizeof un->sun_path;
	char path[sizeof un->sun_path + 1];
	memcpy(path, un->sun_path, n);
	path[n] = 0;
	if (!path[0]) {
		/* Linux abstract namespace: no file, the name only */
		size_t m = n - 1 < cap - 2 ? n - 1 : cap - 2;
		out[0] = '@';
		memcpy(out + 1, un->sun_path + 1, m);
		out[m + 1] = 0;
		return 0;
	}
	return __kosix_resolve(AT_FDCWD, path, out, cap);
}

static long unix_call(int fd, long req, const char *name)
{
	long r = KS4(K_FCALL, fd, req, name, strlen(name));
	return r < 0 ? __kosix_errno(r, 1) : 0;
}

long __kosix_unix_bind(int fd, const struct sockaddr *sa, unsigned len)
{
	char name[512];
	long r = name_of(sa, len, name, sizeof name);
	if (r) return r;
	if (name[0] != '@') {
		long f = __kosix_open(AT_FDCWD, name, O_CREAT | O_EXCL | O_WRONLY);
		if (f < 0) return f == -EEXIST ? -EADDRINUSE : f;
		KS1(K_CLOSE, f);
		__kosix_fd_closed(f);
		uint32_t mode = UNIX_NAME_MARK | 0600;
		long c = KS3(K_OPEN, name, strlen(name), KO_STAT);
		if (c >= 0) {
			KS4(K_FCALL, c, KCALL_CHMOD, &mode, sizeof mode);
			KS1(K_CLOSE, c);
		}
	}
	r = unix_call(fd, CALL_UNIX_BIND, name);
	return r == -EEXIST ? -EADDRINUSE : r;
}

long __kosix_unix_connect(int fd, const struct sockaddr *sa, unsigned len)
{
	char name[512];
	long r = name_of(sa, len, name, sizeof name);
	if (r) return r;
	r = unix_call(fd, CALL_UNIX_CONNECT, name);
	return r == -ENOENT ? -ECONNREFUSED : r;
}

long __kosix_unix_listen(int fd)
{
	long r = KS4(K_FCALL, fd, CALL_UNIX_LISTEN, 0, 0);
	return r < 0 ? -EINVAL : 0;
}

long __kosix_unix_accept(int fd, struct sockaddr *sa, unsigned *len, int flags)
{
	int32_t nonblock = __kosix_is_nonblock(fd);
	long pair = KS4(K_FCALL, fd, CALL_UNIX_ACCEPT, &nonblock, sizeof nonblock);
	if (pair < 0) return __kosix_errno(pair, 1);
	char path[48] = "pipe:/";
	char digits[24];
	int n = 0;
	do {
		digits[n++] = '0' + pair % 10;
		pair /= 10;
	} while (pair);
	char *end = path + 6;
	while (n) *end++ = digits[--n];
	strcpy(end, "/accepted");
	long conn = __kosix_open(AT_FDCWD, path, O_RDWR);
	if (conn < 0) return conn;
	__kosix_set_nonblock(conn, flags & SOCK_NONBLOCK);
	__kosix_set_cloexec(conn, flags & SOCK_CLOEXEC);
	if (sa && len) {
		struct sockaddr_un un = {.sun_family = AF_UNIX};
		size_t m = *len < sizeof(sa_family_t) ? *len : sizeof(sa_family_t);
		memcpy(sa, &un, m);
		*len = sizeof(sa_family_t);
	}
	return conn;
}

static int sent_fds(const struct msghdr *msg, int *out)
{
	int count = 0;
	if (!msg->msg_control) return 0;
	for (struct cmsghdr *c = CMSG_FIRSTHDR((struct msghdr *)msg); c; c = CMSG_NXTHDR((struct msghdr *)msg, c)) {
		if (c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS) continue;
		int n = (c->cmsg_len - CMSG_LEN(0)) / sizeof(int);
		for (int i = 0; i < n && count < FDS_MAX; i++) out[count++] = ((const int *)CMSG_DATA(c))[i];
	}
	return count;
}

long __kosix_unix_sendmsg(int fd, const struct msghdr *msg, int flags)
{
	int fds[FDS_MAX];
	int count = sent_fds(msg, fds);
	size_t total = 0;
	for (size_t i = 0; i < msg->msg_iovlen; i++) total += msg->msg_iov[i].iov_len;
	size_t head = 8 + count * 8;
	char *req = malloc(head + total + 1);
	if (!req) return -ENOMEM;
	int32_t hdr[2] = {count, (flags & MSG_DONTWAIT) || __kosix_is_nonblock(fd)};
	memcpy(req, hdr, sizeof hdr);
	for (int i = 0; i < count; i++) {
		long token = __kosix_fd_park(fds[i]);
		if (token < 0) {
			free(req);
			return -EBADF;
		}
		uint64_t t = token;
		memcpy(req + 8 + i * 8, &t, 8);
	}
	char *at = req + head;
	for (size_t i = 0; i < msg->msg_iovlen; i++) {
		memcpy(at, msg->msg_iov[i].iov_base, msg->msg_iov[i].iov_len);
		at += msg->msg_iov[i].iov_len;
	}
	long r = KS4(K_FCALL, fd, CALL_SENDMSG, req, head + total);
	free(req);
	return r < 0 ? __kosix_errno(r, 1) : r;
}

long __kosix_unix_recvmsg(int fd, struct msghdr *msg, int flags)
{
	size_t total = 0;
	for (size_t i = 0; i < msg->msg_iovlen; i++) total += msg->msg_iov[i].iov_len;
	size_t cap = 8 + FDS_MAX * 8 + total;
	char *buf = malloc(cap);
	if (!buf) return -ENOMEM;
	int32_t req[2] = {(int32_t)total, (flags & MSG_DONTWAIT) || __kosix_is_nonblock(fd)};
	memcpy(buf, req, sizeof req);
	long r = KS4(K_FCALL, fd, CALL_RECVMSG, buf, cap);
	if (r < 0) {
		free(buf);
		return __kosix_errno(r, 1);
	}
	uint32_t ntok, len;
	memcpy(&ntok, buf, 4);
	memcpy(&len, buf + 4, 4);
	if (ntok > FDS_MAX) ntok = FDS_MAX;
	const char *data = buf + 8 + ntok * 8;
	size_t copied = 0;
	for (size_t i = 0; i < msg->msg_iovlen && copied < len; i++) {
		size_t n = msg->msg_iov[i].iov_len < len - copied ? msg->msg_iov[i].iov_len : len - copied;
		memcpy(msg->msg_iov[i].iov_base, data + copied, n);
		copied += n;
	}
	int fds[FDS_MAX];
	int got = 0;
	for (uint32_t i = 0; i < ntok; i++) {
		uint64_t t;
		memcpy(&t, buf + 8 + i * 8, 8);
		long f = __kosix_fd_claim((long)t);
		if (f >= 0) fds[got++] = f;
	}
	free(buf);
	msg->msg_flags = 0;
	size_t room = msg->msg_control ? msg->msg_controllen : 0;
	int fit = room >= CMSG_LEN(0) ? (int)((room - CMSG_LEN(0)) / sizeof(int)) : 0;
	if (fit > got) fit = got;
	for (int i = fit; i < got; i++) KS1(K_CLOSE, fds[i]);
	if (fit < got) msg->msg_flags |= MSG_CTRUNC;
	if (fit == 0) {
		msg->msg_controllen = 0;
		return copied;
	}
	struct cmsghdr *c = (struct cmsghdr *)msg->msg_control;
	c->cmsg_level = SOL_SOCKET;
	c->cmsg_type = SCM_RIGHTS;
	c->cmsg_len = CMSG_LEN(fit * sizeof(int));
	memcpy(CMSG_DATA(c), fds, fit * sizeof(int));
	for (int i = 0; i < fit; i++) __kosix_set_cloexec(fds[i], (flags & MSG_CMSG_CLOEXEC) != 0);
	msg->msg_controllen = CMSG_SPACE(fit * sizeof(int));
	return copied;
}
