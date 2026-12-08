#define _GNU_SOURCE
#include <spawn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "syscall.h"
#include "fdop.h"
#include "../kosix/kosix_impl.h"

extern char **__environ;
int __execvpe(const char *, char *const *, char *const *);

struct plan {
	int stdio[3];
	int opened[16];
	int nopened;
	char cwd[PATH_MAX];
};

static int child_fd(struct plan *p, int fd)
{
	return fd >= 0 && fd < 3 ? p->stdio[fd] : fd;
}

static int apply(struct plan *p, const struct fdop *op)
{
	int fd;
	switch (op->cmd) {
	case FDOP_CLOSE:
		if (op->fd < 3) p->stdio[op->fd] = -1;
		return 0;
	case FDOP_DUP2:
		if (op->fd < 3) p->stdio[op->fd] = child_fd(p, op->srcfd);
		return 0;
	case FDOP_OPEN:
		if (p->nopened == (int)(sizeof p->opened / sizeof *p->opened)) return EMFILE;
		fd = __syscall(SYS_open, op->path, op->oflag, op->mode);
		if (fd < 0) return -fd;
		p->opened[p->nopened++] = fd;
		if (op->fd < 3) p->stdio[op->fd] = fd;
		return 0;
	case FDOP_CHDIR: {
		char full[PATH_MAX];
		struct kosix_stat st;
		if (__kosix_resolve(AT_FDCWD, op->path, full, sizeof full) < 0) return ENAMETOOLONG;
		if (__kosix_stat_path(AT_FDCWD, full, &st) < 0) return ENOENT;
		if (st.kind != KIND_DIR) return ENOTDIR;
		strcpy(p->cwd, strncmp(full, "file:", 5) ? full : full + 5);
		return 0;
	}
	default:
		return ENOSYS;
	}
}

static long spawn_search(const char *file, char *const argv[], char *const envp[], struct plan *p)
{
	if (strchr(file, '/') || strchr(file, ':')) return __kosix_spawn_cwd(file, argv, envp, p->stdio, p->cwd);
	const char *path = getenv("PATH");
	if (!path) path = "/usr/local/bin:/bin:/usr/bin";
	size_t fl = strnlen(file, NAME_MAX + 1);
	if (fl > NAME_MAX) return -ENAMETOOLONG;
	long err = -ENOENT;
	for (const char *s = path;; ) {
		const char *z = strchrnul(s, ':');
		char buf[PATH_MAX];
		size_t dl = z - s;
		if (dl + fl + 2 <= sizeof buf) {
			memcpy(buf, s, dl);
			buf[dl] = '/';
			memcpy(buf + dl + (dl > 0), file, fl + 1);
			long r = __kosix_spawn_cwd(buf, argv, envp, p->stdio, p->cwd);
			if (r >= 0) return r;
			if (r != -ENOENT && r != -ENOTDIR) err = r;
		}
		if (!*z) break;
		s = z + 1;
	}
	return err;
}

int posix_spawn(pid_t *restrict res, const char *restrict path,
	const posix_spawn_file_actions_t *fa,
	const posix_spawnattr_t *restrict attr,
	char *const argv[restrict], char *const envp[restrict])
{
	struct plan p = {.stdio = {0, 1, 2}};
	strcpy(p.cwd, __kosix_cwd());
	int err = 0;
	if (fa && fa->__actions) {
		const struct fdop *op;
		for (op = fa->__actions; op->next; op = op->next);
		for (; op && !err; op = op->prev) err = apply(&p, op);
	}
	if (!err) {
		int search = attr && attr->__fn == (void *)__execvpe;
		long r = search ? spawn_search(path, argv, envp, &p) : __kosix_spawn_cwd(path, argv, envp, p.stdio, p.cwd);
		if (r < 0) err = -r;
		else if (res) *res = r;
	}
	for (int i = 0; i < p.nopened; i++) {
		__syscall(SYS_close, p.opened[i]);
	}
	return err;
}
