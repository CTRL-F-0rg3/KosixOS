#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <time.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/resource.h>
#include <sys/sysinfo.h>
#include <sys/uio.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include "syscall.h"
#include "kstat.h"
#include "kosix_impl.h"

#define ARCH_SET_FS 0x1002
#define ARCH_GET_FS 0x1003
#define FUTEX_CMD_MASK 0x7f

static uint64_t g_fs_base;
static uint64_t g_seed;

long __kosix_errno(long r, int fd_op)
{
	if (r >= 0) return r;
	switch (r) {
	case -1: return -EINVAL;
	case -2: return -ENOSYS;
	case -3: return -ENOMEM;
	case -4: return -EACCES;
	case -5: return fd_op ? -EBADF : -ENOENT;
	case -6: return -EAGAIN;
	case -7: return -EIO;
	case -8: return -EFAULT;
	case -9: return -ETIMEDOUT;
	case -10: return -EEXIST;
	case -11: return -E2BIG;
	case -20: return -ENOENT;
	case -21: return -ENOTDIR;
	case -22: return -EISDIR;
	case -23: return -ENOTEMPTY;
	case -24: return -ENOSPC;
	case -25: return -EIO;
	case -26: return -EROFS;
	case -27: return -ENAMETOOLONG;
	case -28: return -EBADF;
	default: return -EIO;
	}
}

static long fd_ret(long r)
{
	return __kosix_errno(r, 1);
}

static void to_kstat(const struct kosix_stat *k, struct kstat *st)
{
	memset(st, 0, sizeof *st);
	st->st_dev = 1;
	st->st_ino = k->ino ? k->ino : 1;
	st->st_nlink = k->nlink ? k->nlink : 1;
	unsigned type = k->kind == KIND_DIR ? 0040000 : k->kind == KIND_CHAR ? 0020000 : 0100000;
	st->st_mode = type | (k->mode & 07777);
	st->st_size = k->size;
	st->st_blksize = 4096;
	st->st_blocks = (k->size + 511) / 512;
	st->st_atime_sec = k->mtime;
	st->st_mtime_sec = k->mtime;
	st->st_ctime_sec = k->ctime;
}

static long do_fstat(int fd, struct kstat *st)
{
	struct kosix_stat k = {0};
	long r = KS2(K_FSTAT, fd, &k);
	if (r < 0) return fd_ret(r);
	to_kstat(&k, st);
	return 0;
}

static long do_stat(int dirfd, const char *path, struct kstat *st, int flags)
{
	if ((flags & AT_EMPTY_PATH) && (!path || !*path)) return do_fstat(dirfd, st);
	struct kosix_stat k = {0};
	long r = __kosix_stat_path(dirfd, path, &k);
	if (r < 0) return r;
	to_kstat(&k, st);
	return 0;
}

static long rw_vec(int write, int fd, const struct iovec *iov, int cnt)
{
	long total = 0;
	for (int i = 0; i < cnt; i++) {
		if (iov[i].iov_len == 0) continue;
		long r = KS3(write ? K_WRITE : K_READ, fd, iov[i].iov_base, iov[i].iov_len);
		if (r < 0) return total ? total : fd_ret(r);
		total += r;
		if ((size_t)r < iov[i].iov_len) break;
	}
	return total;
}

static long positional(int write, int fd, void *buf, size_t len, long off)
{
	long cur = KS3(K_SEEK, fd, 0, SEEK_CUR);
	if (cur < 0) return -ESPIPE;
	if (KS3(K_SEEK, fd, off, SEEK_SET) < 0) return -EINVAL;
	long r = KS3(write ? K_WRITE : K_READ, fd, buf, len);
	KS3(K_SEEK, fd, cur, SEEK_SET);
	return fd_ret(r);
}

static long do_mmap(void *addr, size_t len, int prot, int flags, int fd, long off)
{
	(void)prot;
	if (len == 0) return -EINVAL;
	if ((flags & MAP_FIXED) && addr) return -ENOMEM;
	long va = KS3(K_VM_MAP, 0, len, 3);
	if (va < 0) return -ENOMEM;
	if (!(flags & MAP_ANONYMOUS) && fd >= 0) {
		long r = positional(0, fd, (void *)va, len, off);
		if (r < 0) {
			KS2(K_VM_UNMAP, va, len);
			return r;
		}
	}
	return va;
}

static long do_uname(struct utsname *u)
{
	memset(u, 0, sizeof *u);
	strcpy(u->sysname, "KosixOS");
	strcpy(u->release, "0.1");
	strcpy(u->version, "kosix microkernel");
	strcpy(u->machine, "x86_64");
	strcpy(u->domainname, "(none)");
	long fd = __kosix_open(AT_FDCWD, "sys:/hostname", O_RDONLY);
	if (fd >= 0) {
		long n = KS3(K_READ, fd, u->nodename, sizeof u->nodename - 1);
		KS1(K_CLOSE, fd);
		while (n > 0 && (u->nodename[n - 1] == '\n' || u->nodename[n - 1] == 0)) n--;
		u->nodename[n > 0 ? n : 0] = 0;
	}
	if (!u->nodename[0]) strcpy(u->nodename, "kosix");
	return 0;
}

static long do_sysinfo(struct sysinfo *si)
{
	struct { uint64_t total, free, uptime_ns, procs; } k;
	if (KS1(K_SYSINFO, &k) < 0) return -EFAULT;
	memset(si, 0, sizeof *si);
	si->uptime = k.uptime_ns / 1000000000ULL;
	si->totalram = k.total;
	si->freeram = k.free;
	si->procs = k.procs;
	si->mem_unit = 1;
	return 0;
}

static long do_clock(clockid_t clk, struct timespec *ts)
{
	uint64_t ns = clk == CLOCK_REALTIME || clk == CLOCK_REALTIME_COARSE ? (uint64_t)KS0(K_CLOCK_REALTIME) : (uint64_t)KS0(K_TIME_NS);
	ts->tv_sec = ns / 1000000000ULL;
	ts->tv_nsec = ns % 1000000000ULL;
	return 0;
}

static long do_sleep(const struct timespec *req, int flags, clockid_t clk)
{
	uint64_t ns = req->tv_sec * 1000000000ULL + req->tv_nsec;
	if (flags & TIMER_ABSTIME) {
		struct timespec now;
		do_clock(clk, &now);
		uint64_t cur = now.tv_sec * 1000000000ULL + now.tv_nsec;
		ns = ns > cur ? ns - cur : 0;
	}
	if (ns) KS1(K_SLEEP_NS, ns);
	return 0;
}

static long do_random(unsigned char *buf, size_t len)
{
	if (!g_seed) g_seed = (uint64_t)KS0(K_TIME_NS) ^ ((uint64_t)KS0(K_CLOCK_REALTIME) << 17) ^ (uint64_t)(uintptr_t)buf;
	for (size_t i = 0; i < len; i++) {
		g_seed ^= g_seed << 13;
		g_seed ^= g_seed >> 7;
		g_seed ^= g_seed << 17;
		buf[i] = (unsigned char)(g_seed >> 24);
	}
	return len;
}

static long do_wait(int pid, int *status, int options)
{
	int32_t code = 0;
	long r = KS3(K_PROC_WAIT, pid, &code, (options & WNOHANG) ? 1 : 0);
	if (r == -6) return 0;
	if (r < 0) return -ECHILD;
	if (status) *status = code >= 128 && code < 192 ? code - 128 : (code & 0xff) << 8;
	return r;
}

static long do_rename(int olddir, const char *from, int newdir, const char *to)
{
	char a[4096], b[4096];
	if (__kosix_resolve(olddir, from, a, sizeof a) < 0 || __kosix_resolve(newdir, to, b, sizeof b) < 0) return -ENAMETOOLONG;
	const char *ca = strchr(a, ':'), *cb = strchr(b, ':');
	if (!ca || !cb || ca - a != cb - b || memcmp(a, b, ca - a)) return -EXDEV;
	size_t la = strlen(a), lb = strlen(cb + 1);
	if (la + 1 + lb >= sizeof a) return -ENAMETOOLONG;
	memcpy(a + la + 1, cb + 1, lb);
	return __kosix_errno(KS2(K_RENAME, a, la + 1 + lb), 0);
}

static long path_op(int op, int dirfd, const char *path)
{
	char full[4096];
	if (__kosix_resolve(dirfd, path, full, sizeof full) < 0) return -ENAMETOOLONG;
	return __kosix_errno(KS2(op, full, strlen(full)), 0);
}

static long do_access(int dirfd, const char *path)
{
	struct kosix_stat k;
	return __kosix_stat_path(dirfd, path, &k) < 0 ? -ENOENT : 0;
}

static long dup_fd(int fd, long target, long min)
{
	if (target >= 0 && target != fd) __kosix_fd_closed(target);
	long r = fd_ret(KS3(K_DUP, fd, target, min));
	if (r >= 0) __kosix_fd_dup(fd, r);
	return r;
}

static long do_fcntl(int fd, int cmd, long arg)
{
	switch (cmd) {
	case F_DUPFD:
	case F_DUPFD_CLOEXEC:
		return dup_fd(fd, -1L, arg);
	case F_GETFD:
	case F_SETFD:
	case F_SETFL:
	case F_SETLK:
	case F_SETLKW:
		return KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0 ? -EBADF : 0;
	case F_GETFL:
		return KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0 ? -EBADF : O_RDWR;
	case F_GETLK:
		((struct flock *)arg)->l_type = F_UNLCK;
		return 0;
	default:
		return -EINVAL;
	}
}

static long do_rlimit(int res, struct rlimit *old)
{
	if (old) {
		old->rlim_cur = res == RLIMIT_STACK ? 1UL << 20 : RLIM_INFINITY;
		old->rlim_max = RLIM_INFINITY;
	}
	return 0;
}

long __kosix_syscall(long n, long a, long b, long c, long d, long e, long f)
{
	switch (n) {
	case SYS_read: return fd_ret(KS3(K_READ, a, b, c));
	case SYS_write: return fd_ret(KS3(K_WRITE, a, b, c));
	case SYS_readv: return rw_vec(0, a, (const struct iovec *)b, c);
	case SYS_writev: return rw_vec(1, a, (const struct iovec *)b, c);
	case SYS_pread64: return positional(0, a, (void *)b, c, d);
	case SYS_pwrite64: return positional(1, a, (void *)b, c, d);
	case SYS_open: return __kosix_open(AT_FDCWD, (const char *)a, b);
	case SYS_openat: return __kosix_open(a, (const char *)b, c);
	case SYS_creat: return __kosix_open(AT_FDCWD, (const char *)a, O_CREAT | O_WRONLY | O_TRUNC);
	case SYS_close:
		__kosix_fd_closed(a);
		return fd_ret(KS1(K_CLOSE, a));
	case SYS_lseek: {
		long r = KS3(K_SEEK, a, b, c);
		if (r == 0) __kosix_dir_reset(a);
		return r < 0 ? (r == -2 ? -ESPIPE : fd_ret(r)) : r;
	}
	case SYS_fstat: return do_fstat(a, (struct kstat *)b);
	case SYS_stat: return do_stat(AT_FDCWD, (const char *)a, (struct kstat *)b, 0);
	case SYS_lstat: return do_stat(AT_FDCWD, (const char *)a, (struct kstat *)b, 0);
	case SYS_newfstatat: return do_stat(a, (const char *)b, (struct kstat *)c, d);
	case SYS_statx: return -ENOSYS;
	case SYS_getdents64: return __kosix_getdents(a, (void *)b, c);
	case SYS_access: return do_access(AT_FDCWD, (const char *)a);
	case SYS_faccessat:
	case SYS_faccessat2: return do_access(a, (const char *)b);
	case SYS_mkdir: return path_op(K_MKDIR, AT_FDCWD, (const char *)a);
	case SYS_mkdirat: return path_op(K_MKDIR, a, (const char *)b);
	case SYS_unlink:
	case SYS_rmdir: return path_op(K_UNLINK, AT_FDCWD, (const char *)a);
	case SYS_unlinkat: return path_op(K_UNLINK, a, (const char *)b);
	case SYS_rename: return do_rename(AT_FDCWD, (const char *)a, AT_FDCWD, (const char *)b);
	case SYS_renameat:
	case SYS_renameat2: return do_rename(a, (const char *)b, c, (const char *)d);
	case SYS_readlink:
	case SYS_readlinkat: return -EINVAL;
	case SYS_symlink:
	case SYS_symlinkat:
	case SYS_link:
	case SYS_linkat: return -EPERM;
	case SYS_truncate: {
		long fd = __kosix_open(AT_FDCWD, (const char *)a, O_WRONLY);
		if (fd < 0) return fd;
		long r = fd_ret(KS2(K_FTRUNCATE, fd, b));
		KS1(K_CLOSE, fd);
		return r;
	}
	case SYS_ftruncate: return fd_ret(KS2(K_FTRUNCATE, a, b));
	case SYS_fsync:
	case SYS_fdatasync: return fd_ret(KS1(K_FSYNC, a));
	case SYS_sync: {
		long fd = __kosix_open(AT_FDCWD, "file:/", O_PATH);
		if (fd >= 0) {
			KS1(K_FSYNC, fd);
			KS1(K_CLOSE, fd);
		}
		return 0;
	}
	case SYS_chmod:
	case SYS_fchmod:
	case SYS_fchmodat:
	case SYS_chown:
	case SYS_fchown:
	case SYS_lchown:
	case SYS_fchownat:
	case SYS_utimensat:
	case SYS_utimes:
	case SYS_futimesat:
	case SYS_flock:
	case SYS_fadvise64:
	case SYS_madvise:
	case SYS_mlock:
	case SYS_munlock:
	case SYS_rt_sigaction:
	case SYS_rt_sigprocmask:
	case SYS_sigaltstack:
	case SYS_set_robust_list:
	case SYS_setpgid:
	case SYS_setuid:
	case SYS_setgid:
	case SYS_setreuid:
	case SYS_setregid:
	case SYS_setresuid:
	case SYS_setresgid:
	case SYS_rt_sigreturn:
	case SYS_rt_sigsuspend:
	case SYS_setitimer:
	case SYS_alarm:
	case SYS_membarrier:
		return 0;
	case SYS_dup: return dup_fd(a, -1L, 0);
	case SYS_dup2:
	case SYS_dup3:
		if (n == SYS_dup3 && a == b) return -EINVAL;
		return dup_fd(a, b, 0);
	case SYS_fcntl: return do_fcntl(a, b, c);
	case SYS_ioctl: return __kosix_ioctl(a, b, (void *)c);
	case SYS_poll: return __kosix_poll((void *)a, b, c);
	case SYS_ppoll: {
		const struct timespec *ts = (const struct timespec *)c;
		return __kosix_poll((void *)a, b, ts ? ts->tv_sec * 1000 + ts->tv_nsec / 1000000 : -1);
	}
	case SYS_select: {
		const struct timeval *tv = (const struct timeval *)e;
		return __kosix_select(a, (void *)b, (void *)c, (void *)d, tv ? tv->tv_sec * 1000 + tv->tv_usec / 1000 : -1);
	}
	case SYS_pselect6: {
		const struct timespec *ts = (const struct timespec *)e;
		return __kosix_select(a, (void *)b, (void *)c, (void *)d, ts ? ts->tv_sec * 1000 + ts->tv_nsec / 1000000 : -1);
	}
	case SYS_mmap: return do_mmap((void *)a, b, c, d, e, f);
	case SYS_mprotect: return KS3(K_VM_PROTECT, a, b, c) < 0 ? -ENOMEM : 0;
	case SYS_munmap: return KS2(K_VM_UNMAP, a, b) < 0 ? -EINVAL : 0;
	case SYS_mremap: return -ENOMEM;
	case SYS_brk: return 0;
	case SYS_arch_prctl:
		if (a == ARCH_SET_FS) {
			g_fs_base = b;
			return KS1(K_FS_BASE, b) < 0 ? -EINVAL : 0;
		}
		if (a == ARCH_GET_FS) {
			*(uint64_t *)b = g_fs_base;
			return 0;
		}
		return -EINVAL;
	case SYS_set_thread_area:
		g_fs_base = a;
		return KS1(K_FS_BASE, a) < 0 ? -EINVAL : 0;
	case SYS_set_tid_address:
	case SYS_gettid:
	case SYS_getpid: return KS0(K_GETPID);
	case SYS_getppid: return 1;
	case SYS_getpgid:
	case SYS_getsid:
	case SYS_getpgrp:
	case SYS_setsid: return KS0(K_GETPID);
	case SYS_getuid:
	case SYS_geteuid:
	case SYS_getgid:
	case SYS_getegid: return 0;
	case SYS_getresuid:
	case SYS_getresgid:
		*(unsigned *)a = *(unsigned *)b = *(unsigned *)c = 0;
		return 0;
	case SYS_getgroups: return 0;
	case SYS_rt_sigpending:
		if (a) memset((void *)a, 0, b ? b : 8);
		return 0;
	case SYS_getitimer:
		if (b) memset((void *)b, 0, 32);
		return 0;
	case SYS_rt_sigtimedwait: return -EAGAIN;
	case SYS_umask: return 022;
	case SYS_uname: return do_uname((struct utsname *)a);
	case SYS_sysinfo: return do_sysinfo((struct sysinfo *)a);
	case SYS_getrlimit: return do_rlimit(a, (struct rlimit *)b);
	case SYS_prlimit64: return do_rlimit(b, (struct rlimit *)d);
	case SYS_setrlimit: return 0;
	case SYS_getrusage:
		memset((void *)b, 0, sizeof(struct rusage));
		return 0;
	case SYS_getcwd: {
		const char *cwd = __kosix_cwd();
		size_t len = strlen(cwd) + 1;
		if (len > (size_t)b) return -ERANGE;
		memcpy((void *)a, cwd, len);
		return len;
	}
	case SYS_chdir: return __kosix_chdir((const char *)a);
	case SYS_fchdir: return __kosix_fchdir(a);
	case SYS_clock_gettime: return do_clock(a, (struct timespec *)b);
	case SYS_clock_getres:
		if (b) *(struct timespec *)b = (struct timespec){0, 1000000};
		return 0;
	case SYS_gettimeofday: {
		struct timespec ts;
		do_clock(CLOCK_REALTIME, &ts);
		if (a) *(struct timeval *)a = (struct timeval){ts.tv_sec, ts.tv_nsec / 1000};
		return 0;
	}
	case SYS_time: {
		long t = (uint64_t)KS0(K_CLOCK_REALTIME) / 1000000000ULL;
		if (a) *(long *)a = t;
		return t;
	}
	case SYS_nanosleep: return do_sleep((const struct timespec *)a, 0, CLOCK_MONOTONIC);
	case SYS_clock_nanosleep: return do_sleep((const struct timespec *)c, b, a);
	case SYS_sched_yield: return KS0(K_YIELD), 0;
	case SYS_getrandom: return do_random((unsigned char *)a, b);
	case SYS_futex:
		if ((b & FUTEX_CMD_MASK) == 0) return *(volatile int *)a != (int)c ? -EAGAIN : -ETIMEDOUT;
		return 0;
	case SYS_wait4: return do_wait(a, (int *)b, c);
	case SYS_kill:
	case SYS_tkill:
	case SYS_tgkill: {
		long pid = n == SYS_tgkill ? b : a;
		int sig = n == SYS_tgkill ? c : b;
		if (sig == 0) return 0;
		if (pid == KS0(K_GETPID) || n != SYS_kill) KS1(K_EXIT, 128 + sig);
		return KS2(K_PROC_KILL, pid, 128 + sig) < 0 ? -ESRCH : 0;
	}
	case SYS_execve: return __kosix_execve((const char *)a, (char *const *)b, (char *const *)c);
	case SYS_exit:
	case SYS_exit_group:
		KS1(K_EXIT, a);
		for (;;) KS0(K_YIELD);
	default:
		return -ENOSYS;
	}
}
