#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include "kosix_impl.h"

#define KCALL_POLL 0x4B50
#define CALL_CONNECT 0x4E01
#define CALL_BIND 0x4E02
#define CALL_SENDTO 0x4E03
#define CALL_RECVFROM 0x4E04
#define CALL_SOCKNAME 0x4E05
#define CALL_PEERNAME 0x4E06
#define CALL_ERROR 0x4E07
#define CALL_SHUTDOWN 0x4E08
#define CALL_LISTEN 0x4E09
#define CALL_ACCEPT 0x4E0A

#define PROTO_TCP 1
#define PROTO_UDP 2
#define ENDPOINT 6
#define CONNECT_NONBLOCK 1

struct name {
	unsigned char endpoint[ENDPOINT];
	unsigned char proto;
};

static long call(int fd, long req, void *buf, size_t len)
{
	return KS4(K_FCALL, fd, req, buf, len);
}

static int proto_of(int fd)
{
	struct name n;
	if (call(fd, CALL_SOCKNAME, &n, sizeof n) < 0) return 0;
	return n.proto;
}

static int to_endpoint(const struct sockaddr *sa, socklen_t len, unsigned char out[ENDPOINT])
{
	if (!sa || len < sizeof(struct sockaddr_in)) return -EINVAL;
	if (sa->sa_family != AF_INET) return -EAFNOSUPPORT;
	const struct sockaddr_in *sin = (const struct sockaddr_in *)sa;
	memcpy(out, &sin->sin_addr, 4);
	memcpy(out + 4, &sin->sin_port, 2);
	return 0;
}

static void from_endpoint(const unsigned char in[ENDPOINT], struct sockaddr *sa, socklen_t *len)
{
	if (!sa || !len) return;
	struct sockaddr_in sin = {.sin_family = AF_INET};
	memcpy(&sin.sin_addr, in, 4);
	memcpy(&sin.sin_port, in + 4, 2);
	socklen_t n = *len < sizeof sin ? *len : sizeof sin;
	memcpy(sa, &sin, n);
	*len = sizeof sin;
}

static long status_call(int fd, long req, void *buf, size_t len)
{
	long r = call(fd, req, buf, len);
	if (r < 0) return __kosix_errno(r, 1);
	int32_t err;
	memcpy(&err, buf, sizeof err);
	return -err;
}

long __kosix_socket(int domain, int type, int protocol)
{
	(void)protocol;
	if (domain == AF_UNIX) return __kosix_unix_socket(type);
	if (domain != AF_INET) return -EAFNOSUPPORT;
	const char *path;
	switch (type & 0xf) {
	case SOCK_STREAM: path = "net:tcp"; break;
	case SOCK_DGRAM: path = "net:udp"; break;
	default: return -EPROTONOSUPPORT;
	}
	long fd = __kosix_open(AT_FDCWD, path, O_RDWR);
	if (fd == -ENOENT) return -EAFNOSUPPORT;
	if (fd < 0) return fd;
	__kosix_set_nonblock(fd, type & SOCK_NONBLOCK);
	__kosix_set_cloexec(fd, type & SOCK_CLOEXEC);
	return fd;
}

long __kosix_connect(int fd, const struct sockaddr *sa, socklen_t len)
{
	if (sa && sa->sa_family == AF_UNIX) return __kosix_unix_connect(fd, sa, len);
	unsigned char req[ENDPOINT + 4] = {0};
	int r = to_endpoint(sa, len, req);
	if (r) return r;
	req[ENDPOINT] = __kosix_is_nonblock(fd) ? CONNECT_NONBLOCK : 0;
	return status_call(fd, CALL_CONNECT, req, sizeof req);
}

long __kosix_bind(int fd, const struct sockaddr *sa, socklen_t len)
{
	if (sa && sa->sa_family == AF_UNIX) return __kosix_unix_bind(fd, sa, len);
	unsigned char req[ENDPOINT + 4] = {0};
	int r = to_endpoint(sa, len, req);
	if (r) return r;
	return status_call(fd, CALL_BIND, req, sizeof req);
}

long __kosix_listen(int fd, int backlog)
{
	if (__kosix_is_pipe(fd)) return __kosix_unix_listen(fd);
	int32_t req = backlog;
	return status_call(fd, CALL_LISTEN, &req, sizeof req);
}

struct accepted {
	int32_t err;
	uint32_t token;
	unsigned char peer[ENDPOINT];
};

long __kosix_accept(int fd, struct sockaddr *sa, socklen_t *salen, int flags)
{
	if (__kosix_is_pipe(fd)) return __kosix_unix_accept(fd, sa, salen, flags);
	struct accepted a = {0};
	unsigned char *req = (unsigned char *)&a;
	req[0] = __kosix_is_nonblock(fd) ? CONNECT_NONBLOCK : 0;
	long r = status_call(fd, CALL_ACCEPT, &a, sizeof a);
	if (r) return r;
	char path[32] = "net:accepted/";
	char digits[12];
	int n = 0;
	uint32_t token = a.token;
	do {
		digits[n++] = '0' + token % 10;
		token /= 10;
	} while (token);
	char *end = path + 13;
	while (n) *end++ = digits[--n];
	*end = 0;
	long conn = __kosix_open(AT_FDCWD, path, O_RDWR);
	if (conn < 0) return conn;
	__kosix_set_nonblock(conn, flags & SOCK_NONBLOCK);
	__kosix_set_cloexec(conn, flags & SOCK_CLOEXEC);
	from_endpoint(a.peer, sa, salen);
	return conn;
}

static long wait_ready(int fd, int events, int dontwait)
{
	if (__kosix_would_block(fd, events)) return -EAGAIN;
	if (!dontwait) return 0;
	struct kosix_poll p = {events, 0};
	long r = call(fd, KCALL_POLL, &p, sizeof p);
	return r >= 0 && (r & (events | POLLHUP | POLLERR)) == 0 ? -EAGAIN : 0;
}

long __kosix_sendto(int fd, const void *buf, size_t len, int flags, const struct sockaddr *sa, socklen_t salen)
{
	long ready = wait_ready(fd, POLLOUT, flags & MSG_DONTWAIT);
	if (ready) return ready;
	if (!sa || proto_of(fd) != PROTO_UDP) return __kosix_errno(KS3(K_WRITE, fd, buf, len), 1);
	unsigned char *req = malloc(ENDPOINT + len);
	if (!req) return -ENOMEM;
	int r = to_endpoint(sa, salen, req);
	if (r) {
		free(req);
		return r;
	}
	memcpy(req + ENDPOINT, buf, len);
	long n = call(fd, CALL_SENDTO, req, ENDPOINT + len);
	free(req);
	return n < 0 ? (n == -6 ? -EAGAIN : __kosix_errno(n, 1)) : (long)len;
}

long __kosix_recvfrom(int fd, void *buf, size_t len, int flags, struct sockaddr *sa, socklen_t *salen)
{
	long ready = wait_ready(fd, POLLIN, flags & MSG_DONTWAIT);
	if (ready) return ready;
	if (proto_of(fd) != PROTO_UDP) {
		long n = __kosix_errno(KS3(K_READ, fd, buf, len), 1);
		if (n >= 0 && sa && salen) {
			unsigned char peer[ENDPOINT];
			if (call(fd, CALL_PEERNAME, peer, sizeof peer) >= 0) from_endpoint(peer, sa, salen);
		}
		return n;
	}
	unsigned char *reply = malloc(ENDPOINT + len);
	if (!reply) return -ENOMEM;
	long n = call(fd, CALL_RECVFROM, reply, ENDPOINT + len);
	if (n < 0) {
		free(reply);
		return __kosix_errno(n, 1);
	}
	long payload = n > ENDPOINT ? n - ENDPOINT : 0;
	memcpy(buf, reply + ENDPOINT, payload);
	from_endpoint(reply, sa, salen);
	free(reply);
	return payload;
}

static size_t iov_total(const struct msghdr *msg)
{
	size_t total = 0;
	for (int i = 0; i < (int)msg->msg_iovlen; i++) total += msg->msg_iov[i].iov_len;
	return total;
}

long __kosix_sendmsg(int fd, const struct msghdr *msg, int flags)
{
	if (__kosix_is_pipe(fd)) return __kosix_unix_sendmsg(fd, msg, flags);
	size_t total = iov_total(msg);
	char *flat = malloc(total ? total : 1);
	if (!flat) return -ENOMEM;
	size_t at = 0;
	for (int i = 0; i < (int)msg->msg_iovlen; i++) {
		memcpy(flat + at, msg->msg_iov[i].iov_base, msg->msg_iov[i].iov_len);
		at += msg->msg_iov[i].iov_len;
	}
	long r = __kosix_sendto(fd, flat, total, flags, msg->msg_name, msg->msg_namelen);
	free(flat);
	return r;
}

long __kosix_recvmsg(int fd, struct msghdr *msg, int flags)
{
	if (__kosix_is_pipe(fd)) return __kosix_unix_recvmsg(fd, msg, flags);
	size_t total = iov_total(msg);
	char *flat = malloc(total ? total : 1);
	if (!flat) return -ENOMEM;
	long r = __kosix_recvfrom(fd, flat, total, flags, msg->msg_name, msg->msg_name ? &msg->msg_namelen : 0);
	size_t at = 0;
	for (int i = 0; r > 0 && i < (int)msg->msg_iovlen && at < (size_t)r; i++) {
		size_t n = msg->msg_iov[i].iov_len < (size_t)r - at ? msg->msg_iov[i].iov_len : (size_t)r - at;
		memcpy(msg->msg_iov[i].iov_base, flat + at, n);
		at += n;
	}
	free(flat);
	msg->msg_controllen = 0;
	msg->msg_flags = 0;
	return r;
}

static long unix_name(int fd, struct sockaddr *sa, socklen_t *len)
{
	if (!__kosix_is_pipe(fd)) return 1;
	if (sa && len && *len >= sizeof(sa_family_t)) sa->sa_family = AF_UNIX;
	if (len) *len = sizeof(sa_family_t);
	return 0;
}

long __kosix_getsockname(int fd, struct sockaddr *sa, socklen_t *len)
{
	if (!unix_name(fd, sa, len)) return 0;
	struct name n;
	long r = call(fd, CALL_SOCKNAME, &n, sizeof n);
	if (r < 0) return r == -2 ? -ENOTSOCK : __kosix_errno(r, 1);
	from_endpoint(n.endpoint, sa, len);
	return 0;
}

long __kosix_getpeername(int fd, struct sockaddr *sa, socklen_t *len)
{
	if (!unix_name(fd, sa, len)) return 0;
	unsigned char peer[ENDPOINT];
	long r = call(fd, CALL_PEERNAME, peer, sizeof peer);
	if (r < 0) return r == -2 ? -ENOTSOCK : -ENOTCONN;
	from_endpoint(peer, sa, len);
	return 0;
}

static long put_int(void *val, socklen_t *len, int value)
{
	if (!val || !len || *len < sizeof(int)) return -EINVAL;
	memcpy(val, &value, sizeof value);
	*len = sizeof value;
	return 0;
}

long __kosix_getsockopt(int fd, int level, int opt, void *val, socklen_t *len)
{
	if (level == SOL_SOCKET && opt == SO_ERROR) {
		int32_t err = 0;
		long r = status_call(fd, CALL_ERROR, &err, sizeof err);
		return put_int(val, len, r < 0 ? (int)-r : 0);
	}
	if (level == SOL_SOCKET && opt == SO_TYPE) return put_int(val, len, proto_of(fd) == PROTO_UDP ? SOCK_DGRAM : SOCK_STREAM);
	if (level == SOL_SOCKET && (opt == SO_RCVBUF || opt == SO_SNDBUF)) return put_int(val, len, 256 * 1024);
	return put_int(val, len, 0);
}

long __kosix_setsockopt(int fd, int level, int opt, const void *val, socklen_t len)
{
	(void)fd, (void)level, (void)opt, (void)val, (void)len;
	return 0;
}

long __kosix_shutdown(int fd, int how)
{
	if (how == SHUT_RD) return 0;
	long r = call(fd, CALL_SHUTDOWN, 0, 0);
	return r == -2 ? 0 : r < 0 ? __kosix_errno(r, 1) : 0;
}
