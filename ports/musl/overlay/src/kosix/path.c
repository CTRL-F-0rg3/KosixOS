#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include "kosix_impl.h"

#define PATH_CAP 4096
#define FD_PATH 256

extern char **__environ;

static char g_cwd[PATH_CAP];
static char g_fd_path[KOSIX_FD_MAX][FD_PATH];

static int scheme_len(const char *p)
{
	int i = 0;
	while ((p[i] >= 'a' && p[i] <= 'z') || (p[i] >= '0' && p[i] <= '9') || p[i] == '-' || p[i] == '_' || p[i] == '.') i++;
	return i > 0 && p[i] == ':' ? i : -1;
}

static void normalize(char *path)
{
	char *out = path;
	const char *in = path;
	char *root = out;
	*out++ = '/';
	while (*in) {
		while (*in == '/') in++;
		if (!*in) break;
		const char *end = in;
		while (*end && *end != '/') end++;
		size_t n = end - in;
		if (n == 1 && in[0] == '.') {
		} else if (n == 2 && in[0] == '.' && in[1] == '.') {
			if (out > root + 1) {
				out--;
				while (out > root + 1 && out[-1] != '/') out--;
			}
		} else {
			if (out > root + 1) *out++ = '/';
			memmove(out, in, n);
			out += n;
		}
		in = end;
	}
	if (out > root + 1 && out[-1] == '/') out--;
	*out = 0;
}

const char *__kosix_cwd(void)
{
	if (!g_cwd[0]) {
		strcpy(g_cwd, "/");
		for (char **e = __environ; e && *e; e++) {
			if (!strncmp(*e, "PWD=", 4) && (*e)[4] && strlen(*e + 4) < PATH_CAP) {
				strcpy(g_cwd, *e + 4);
				break;
			}
		}
	}
	return g_cwd;
}

static const char *dev_alias(const char *path)
{
	static const char *map[][2] = {
		{"/dev/null", "sys:/null"},
		{"/dev/zero", "sys:/zero"},
		{"/dev/random", "sys:/random"},
		{"/dev/urandom", "sys:/random"},
	};
	for (size_t i = 0; i < sizeof map / sizeof *map; i++) {
		if (!strcmp(path, map[i][0])) return map[i][1];
	}
	return 0;
}

static int join(const char *base, const char *rel, char *out, size_t cap)
{
	size_t bl = strlen(base), rl = strlen(rel);
	if (bl + rl + 2 > cap) return -ENAMETOOLONG;
	memcpy(out, base, bl);
	out[bl] = '/';
	memcpy(out + bl + 1, rel, rl + 1);
	return 0;
}

int __kosix_resolve(int dirfd, const char *path, char *out, size_t cap)
{
	char tmp[PATH_CAP];
	if (!path) return -EFAULT;
	if (!*path) return -ENOENT;
	int sl = scheme_len(path);
	if (sl < 0) {
		const char *alias = dev_alias(path);
		if (alias) path = alias, sl = scheme_len(path);
	}
	if (sl >= 0) {
		if (strlen(path) + 2 > sizeof tmp) return -ENAMETOOLONG;
		memcpy(tmp, path, sl + 1);
		tmp[sl + 1] = '/';
		strcpy(tmp + sl + 2, path + sl + 1);
	} else if (path[0] == '/') {
		if (strlen(path) + 6 > sizeof tmp) return -ENAMETOOLONG;
		strcpy(tmp, "file:/");
		strcpy(tmp + 6, path);
	} else {
		const char *base = __kosix_cwd();
		if (dirfd != AT_FDCWD) {
			if (dirfd < 0 || dirfd >= KOSIX_FD_MAX || !g_fd_path[dirfd][0]) return -EBADF;
			base = g_fd_path[dirfd];
		}
		char joined[PATH_CAP];
		if (join(base, path, joined, sizeof joined) < 0) return -ENAMETOOLONG;
		return __kosix_resolve(AT_FDCWD, joined, out, cap);
	}
	sl = scheme_len(tmp);
	normalize(tmp + sl + 1);
	if (strlen(tmp) + 1 > cap) return -ENAMETOOLONG;
	strcpy(out, tmp);
	return 0;
}

static void display(const char *full, char *out, size_t cap)
{
	if (!strncmp(full, "file:", 5)) full += 5;
	size_t n = strlen(full);
	if (n >= cap) n = cap - 1;
	memcpy(out, full, n);
	out[n] = 0;
}

static int open_flags(int flags)
{
	int k = 0;
	if (flags & O_PATH) return KO_STAT;
	switch (flags & O_ACCMODE) {
	case O_RDONLY: k = KO_READ; break;
	case O_WRONLY: k = KO_WRITE; break;
	default: k = KO_READ | KO_WRITE; break;
	}
	if (flags & O_CREAT) k |= KO_CREATE;
	if (flags & O_EXCL) k |= KO_EXCL;
	if (flags & O_TRUNC) k |= KO_TRUNC;
	if (flags & O_APPEND) k |= KO_APPEND;
	if (flags & O_DIRECTORY) k |= KO_DIR;
	return k;
}

long __kosix_open(int dirfd, const char *path, int flags)
{
	if (path && !strcmp(path, "/dev/tty")) return __kosix_errno(KS3(K_DUP, 0, -1L, 0), 1);
	if (path && (!strcmp(path, "/dev/stdin") || !strcmp(path, "/dev/stdout") || !strcmp(path, "/dev/stderr"))) {
		int src = path[5] == 'i' ? 0 : path[8] == 'o' ? 1 : 2;
		return __kosix_errno(KS3(K_DUP, src, -1L, 0), 1);
	}
	char full[PATH_CAP];
	int r = __kosix_resolve(dirfd, path, full, sizeof full);
	if (r < 0) return r;
	long fd = KS3(K_OPEN, full, strlen(full), open_flags(flags));
	if (fd < 0) return fd == -7 ? -EIO : __kosix_errno(fd, 0);
	if (fd < KOSIX_FD_MAX) {
		display(full, g_fd_path[fd], FD_PATH);
		__kosix_dir_reset(fd);
		__kosix_set_nonblock(fd, flags & O_NONBLOCK);
		__kosix_set_cloexec(fd, flags & O_CLOEXEC);
	}
	return fd;
}

long __kosix_stat_path(int dirfd, const char *path, struct kosix_stat *st)
{
	char full[PATH_CAP];
	int r = __kosix_resolve(dirfd, path, full, sizeof full);
	if (r < 0) return r;
	long fd = KS3(K_OPEN, full, strlen(full), KO_STAT);
	if (fd < 0) return __kosix_errno(fd, 0);
	*st = (struct kosix_stat){0};
	long s = KS2(K_FSTAT, fd, st);
	KS1(K_CLOSE, fd);
	return s < 0 ? __kosix_errno(s, 0) : 0;
}

long __kosix_chdir(const char *path)
{
	char full[PATH_CAP];
	struct kosix_stat st;
	int r = __kosix_resolve(AT_FDCWD, path, full, sizeof full);
	if (r < 0) return r;
	long s = __kosix_stat_path(AT_FDCWD, full, &st);
	if (s < 0) return s;
	if (st.kind != KIND_DIR) return -ENOTDIR;
	display(full, g_cwd, sizeof g_cwd);
	return 0;
}

long __kosix_fchdir(int fd)
{
	if (fd < 0 || fd >= KOSIX_FD_MAX || !g_fd_path[fd][0]) return -EBADF;
	return __kosix_chdir(g_fd_path[fd]);
}

void __kosix_fd_dup(int from, int to)
{
	if (from < 0 || from >= KOSIX_FD_MAX || to < 0 || to >= KOSIX_FD_MAX || from == to) return;
	memcpy(g_fd_path[to], g_fd_path[from], FD_PATH);
	__kosix_dir_reset(to);
	__kosix_epoll_dup(from, to);
	__kosix_memfd_dup(from, to);
	__kosix_packet_dup(from, to);
	__kosix_set_nonblock(to, __kosix_is_nonblock(from));
	__kosix_set_cloexec(to, 0);
}

void __kosix_fd_closed(int fd)
{
	if (fd < 0 || fd >= KOSIX_FD_MAX) return;
	__kosix_epoll_closed(fd);
	__kosix_memfd_closed(fd);
	__kosix_packet_closed(fd);
	g_fd_path[fd][0] = 0;
	__kosix_dir_reset(fd);
	__kosix_set_nonblock(fd, 0);
	__kosix_set_cloexec(fd, 0);
}
