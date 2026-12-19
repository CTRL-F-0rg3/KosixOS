#define _GNU_SOURCE
#include <errno.h>
#include <limits.h>
#include <fcntl.h>
#include <string.h>
#include <poll.h>
#include <signal.h>
#include <time.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/resource.h>
#include <sys/socket.h>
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
#define VM_MAP_KEEP 0x100
#define FUTEX_WAIT 0
#define FUTEX_WAKE 1
#define FUTEX_REQUEUE 3
#define FUTEX_CMP_REQUEUE 4
#define FUTEX_WAIT_BITSET 9
#define FUTEX_WAKE_BITSET 10
#define FUTEX_CLOCK_REALTIME 256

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
	case -29: return -EPIPE;
	default: return -EIO;
	}
}

static long fd_ret(long r)
{
	return __kosix_errno(r, 1);
}

static unsigned file_type(uint32_t kind)
{
	switch (kind) {
	case KIND_DIR: return S_IFDIR;
	case KIND_CHAR: return S_IFCHR;
	case KIND_FIFO: return S_IFIFO;
	case KIND_SOCKET: return S_IFSOCK;
	default: return S_IFREG;
	}
}

static void to_kstat(const struct kosix_stat *k, struct kstat *st)
{
	memset(st, 0, sizeof *st);
	st->st_dev = 1;
	st->st_ino = k->ino ? k->ino : 1;
	st->st_nlink = k->nlink ? k->nlink : 1;
	st->st_mode = file_type(k->kind) | (k->mode & 07777);
	/* AF_UNIX socket names are empty files marked with the sticky bit (unix.c) */
	if (S_ISREG(st->st_mode) && (k->mode & UNIX_NAME_MARK) && k->size == 0)
		st->st_mode = S_IFSOCK | (k->mode & 0777);
	st->st_uid = k->owner & 0xffff;
	st->st_gid = k->owner >> 16;
	st->st_size = k->size;
	st->st_blksize = 4096;
	st->st_blocks = (k->size + 511) / 512;
	st->st_atime_sec = k->mtime;
	st->st_mtime_sec = k->mtime;
	st->st_ctime_sec = k->ctime;
}

static long do_fstat(int fd, struct kstat *st)
{
	if (__kosix_is_memfd(fd)) {
		memset(st, 0, sizeof *st);
		st->st_mode = S_IFREG | 0600;
		st->st_size = __kosix_memfd_size(fd);
		st->st_blksize = 4096;
		st->st_nlink = 1;
		return 0;
	}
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
	if (__kosix_would_block(fd, write ? POLLOUT : POLLIN)) return -EAGAIN;
	long total = 0;
	for (int i = 0; i < cnt; i++) {
		if (iov[i].iov_len == 0) continue;
		long r = KS3(write ? K_WRITE : K_READ, fd, iov[i].iov_base, iov[i].iov_len);
		if (r < 0) return total ? total : fd_ret(r);
		total += r;
		if (!write || (size_t)r < iov[i].iov_len) break;
	}
	return total;
}

static long positional(int write, int fd, void *buf, size_t len, long off)
{
	if (off < 0) return -EINVAL;
	size_t done = 0;
	long r = 0;
	while (done < len) {
		r = KS4(write ? K_PWRITE : K_PREAD, fd, (char *)buf + done, len - done, off + done);
		if (r <= 0) break;
		done += r;
	}
	return done > 0 ? (long)done : fd_ret(r);
}

static long do_mmap(void *addr, size_t len, int prot, int flags, int fd, long off)
{
	if (len == 0) return -EINVAL;
	int fixed = (flags & MAP_FIXED) != 0;
	if (fixed && ((uintptr_t)addr & 4095)) return -EINVAL;
	int from_file = !(flags & MAP_ANONYMOUS) && fd >= 0;
	if (from_file && __kosix_is_memfd(fd)) {
		if (fixed) return -EINVAL;
		return __kosix_memfd_map(fd, len, off);
	}
	int map_prot = from_file ? PROT_READ | PROT_WRITE : prot;
	long va = -1;
	if (!fixed && addr && !((uintptr_t)addr & 4095)) va = KS3(K_VM_MAP, addr, len, map_prot | VM_MAP_KEEP);
	if (va < 0) va = KS3(K_VM_MAP, fixed ? addr : 0, len, map_prot);
	if (va < 0) return -ENOMEM;
	if (from_file) {
		long r = positional(0, fd, (void *)va, len, off);
		if (r < 0) {
			KS2(K_VM_UNMAP, va, len);
			return r;
		}
		if (prot != (PROT_READ | PROT_WRITE)) KS3(K_VM_PROTECT, va, len, prot);
		if ((flags & MAP_SHARED) && (prot & PROT_WRITE) && __kosix_shared_remember((void *)va, len, fd, off) < 0) {
			KS2(K_VM_UNMAP, va, len);
			return -ENOMEM;
		}
	}
	return va;
}

struct kosix_sysinfo {
	uint64_t total, free, uptime_ns, procs, cpus;
	char version[48];
};

static uint64_t thread_pointer(void)
{
	uint64_t tp;
	__asm__ ("mov %%fs:0, %0" : "=r"(tp));
	return tp;
}

static long futex_block(volatile int *word, int expected, uint64_t ns)
{
	switch (KS3(K_FUTEX_WAIT, word, expected, ns)) {
	case 0: return 0;
	case KE_AGAIN: return -EAGAIN;
	case KE_TIMEDOUT: return -ETIMEDOUT;
	default: return -EFAULT;
	}
}

static long futex_wait(volatile int *word, int expected, const struct timespec *timeout)
{
	if (!timeout) return futex_block(word, expected, 0);
	if (timeout->tv_sec < 0 || timeout->tv_nsec < 0) return -ETIMEDOUT;
	uint64_t ns = (uint64_t)timeout->tv_sec * 1000000000ULL + timeout->tv_nsec;
	if (ns == 0) return *word == expected ? -ETIMEDOUT : -EAGAIN;
	return futex_block(word, expected, ns);
}

static long futex_wait_until(volatile int *word, int expected, const struct timespec *deadline, int realtime)
{
	if (!deadline) return futex_block(word, expected, 0);
	if (deadline->tv_sec < 0 || deadline->tv_nsec < 0) return -ETIMEDOUT;
	uint64_t until = (uint64_t)deadline->tv_sec * 1000000000ULL + deadline->tv_nsec;
	uint64_t now = (uint64_t)(realtime ? KS0(K_CLOCK_REALTIME) : KS0(K_TIME_NS));
	if (until <= now) return *word == expected ? -ETIMEDOUT : -EAGAIN;
	return futex_block(word, expected, until - now);
}

static long do_futex(volatile int *word, int op, int val, void *timeout, long val2)
{
	switch (op & FUTEX_CMD_MASK) {
	case FUTEX_WAIT: return futex_wait(word, val, timeout);
	case FUTEX_WAIT_BITSET: return futex_wait_until(word, val, timeout, op & FUTEX_CLOCK_REALTIME);
	case FUTEX_WAKE:
	case FUTEX_WAKE_BITSET: return KS2(K_FUTEX_WAKE, word, val);
	case FUTEX_REQUEUE:
	case FUTEX_CMP_REQUEUE: return KS2(K_FUTEX_WAKE, word, val + val2);
	default: return -ENOSYS;
	}
}

static long do_uname(struct utsname *u)
{
	struct kosix_sysinfo k;
	memset(u, 0, sizeof *u);
	strcpy(u->sysname, "KosixOS");
	if (KS1(K_SYSINFO, &k) >= 0) {
		k.version[sizeof k.version - 1] = 0;
		strncpy(u->release, k.version, sizeof u->release - 1);
	} else {
		strcpy(u->release, "?");
	}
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
	struct kosix_sysinfo k;
	if (KS1(K_SYSINFO, &k) < 0) return -EFAULT;
	memset(si, 0, sizeof *si);
	si->uptime = k.uptime_ns / 1000000000ULL;
	si->totalram = k.total;
	si->freeram = k.free;
	si->procs = k.procs;
	si->mem_unit = 1;
	return 0;
}

static long do_affinity(size_t size, unsigned char *mask)
{
	struct kosix_sysinfo k;
	if (KS1(K_SYSINFO, &k) < 0) return -EFAULT;
	size_t used = (k.cpus + 63) / 64 * 8;
	if (size < used) return -EINVAL;
	memset(mask, 0, used);
	for (uint64_t cpu = 0; cpu < k.cpus; cpu++) mask[cpu / 8] |= 1 << cpu % 8;
	return used;
}

struct kosix_sched {
	int32_t policy, priority;
	uint64_t runtime_ns, vruntime_ns, switches, wait_ns;
};

struct kosix_proc_info {
	uint64_t pid, state, caps;
	char name[16];
	uint64_t parent;
	uint32_t uid, gid;
	uint64_t threads, cpu_ns, started_ns;
	int64_t nice;
};

static long thread_cpu_ns(long tid, uint64_t *ns)
{
	struct kosix_sched s;
	long r = KS2(K_SCHED_GET, tid, &s);
	if (r < 0) return -EINVAL;
	*ns = s.runtime_ns;
	return 0;
}

static long process_cpu_ns(long pid, uint64_t *ns)
{
	struct kosix_proc_info info;
	for (long cursor = 0; (cursor = KS2(K_PROC_INFO, cursor, &info)) > 0;) {
		if ((long)info.pid == pid) {
			*ns = info.cpu_ns;
			return 0;
		}
	}
	return -EINVAL;
}

/* pthread_getcpuclockid and clock_getcpuclockid encode the id as
   (-id-1)*8 + 6 for a thread and (-id-1)*8 + 2 for a process. */
static long cpu_clock(clockid_t clk, uint64_t *ns)
{
	if (clk == CLOCK_THREAD_CPUTIME_ID) return thread_cpu_ns(0, ns);
	if (clk == CLOCK_PROCESS_CPUTIME_ID) return process_cpu_ns(KS0(K_GETPID), ns);
	long id = ~(clk >> 3);
	return clk & 4 ? thread_cpu_ns(id, ns) : process_cpu_ns(id, ns);
}

static long do_clock(clockid_t clk, struct timespec *ts)
{
	uint64_t ns;
	if (clk == CLOCK_REALTIME || clk == CLOCK_REALTIME_COARSE) {
		ns = KS0(K_CLOCK_REALTIME);
	} else if (clk == CLOCK_THREAD_CPUTIME_ID || clk == CLOCK_PROCESS_CPUTIME_ID || clk < 0) {
		long r = cpu_clock(clk, &ns);
		if (r < 0) return r;
	} else {
		ns = KS0(K_TIME_NS);
	}
	ts->tv_sec = ns / 1000000000ULL;
	ts->tv_nsec = ns % 1000000000ULL;
	return 0;
}

static long do_rusage(int who, struct rusage *ru)
{
	uint64_t ns = 0;
	memset(ru, 0, sizeof(*ru));
	if (who == RUSAGE_THREAD) thread_cpu_ns(0, &ns);
	else if (who == RUSAGE_SELF) process_cpu_ns(KS0(K_GETPID), &ns);
	ru->ru_utime.tv_sec = ns / 1000000000ULL;
	ru->ru_utime.tv_usec = ns % 1000000000ULL / 1000;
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

static struct kosix_cred current_cred(void)
{
	struct kosix_cred c = {0};
	KS2(K_CRED_GET, 0, &c);
	return c;
}

static long apply_cred(struct kosix_cred *c)
{
	return KS3(K_CRED_SET, 0, c, 0) < 0 ? -EPERM : 0;
}

static long set_ids(long uid, long gid)
{
	struct kosix_cred c = current_cred();
	if (uid != -1) c.uid = uid;
	if (gid != -1) c.gid = gid;
	return apply_cred(&c);
}

static long get_groups(int size, unsigned *list)
{
	struct kosix_cred c = current_cred();
	int n = c.ngroups < KOSIX_GROUPS ? c.ngroups : KOSIX_GROUPS;
	if (size == 0) return n;
	if (size < n) return -EINVAL;
	for (int i = 0; i < n; i++) list[i] = c.groups[i];
	return n;
}

static long set_groups(size_t n, const unsigned *list)
{
	if (n > KOSIX_GROUPS) return -EINVAL;
	struct kosix_cred c = current_cred();
	c.ngroups = n;
	for (size_t i = 0; i < n; i++) c.groups[i] = list[i];
	return apply_cred(&c);
}

/* chmod and chown are requests on an open file; paths are opened just for
   their metadata. */
static long attr_call(int fd, unsigned long req, void *arg, size_t len)
{
	return __kosix_errno(KS4(K_FCALL, fd, req, arg, len), 0);
}

static long attr_path(int dirfd, const char *path, unsigned long req, void *arg, size_t len)
{
	char full[4096];
	if (__kosix_resolve(dirfd, path, full, sizeof full) < 0) return -ENAMETOOLONG;
	long fd = KS3(K_OPEN, full, strlen(full), KO_STAT);
	if (fd < 0) return __kosix_errno(fd, 0);
	long r = attr_call(fd, req, arg, len);
	KS1(K_CLOSE, fd);
	return r;
}

static long do_chmod(int dirfd, const char *path, int fd, unsigned mode)
{
	uint32_t m = mode & 07777;
	/* chmod on a bound AF_UNIX name keeps it a socket (unix.c) */
	struct kosix_stat k = {0};
	long found = path ? __kosix_stat_path(dirfd, path, &k) : KS2(K_FSTAT, fd, &k);
	if (found >= 0 && k.kind != KIND_DIR && (k.mode & UNIX_NAME_MARK) && k.size == 0) m |= UNIX_NAME_MARK;
	return path ? attr_path(dirfd, path, KCALL_CHMOD, &m, sizeof m) : attr_call(fd, KCALL_CHMOD, &m, sizeof m);
}

static long do_chown(int dirfd, const char *path, int fd, long uid, long gid)
{
	uint32_t ids[2] = {(uint32_t)uid, (uint32_t)gid};
	return path ? attr_path(dirfd, path, KCALL_CHOWN, ids, sizeof ids) : attr_call(fd, KCALL_CHOWN, ids, sizeof ids);
}

static long path_op(int op, int dirfd, const char *path);

/* The file system creates directories 0755; private ones (mkdir 0700, as
 * wineserver and ssh want) get their mode afterwards. */
#ifndef ARCH_SET_GS
#define ARCH_SET_GS 0x1001
#define ARCH_GET_GS 0x1004
#endif

static long do_mkdir(int dirfd, const char *path, unsigned mode)
{
	long r = path_op(K_MKDIR, dirfd, path);
	unsigned wanted = mode & 07777 & ~022;
	if (r == 0 && wanted != 0755) do_chmod(dirfd, path, -1, wanted);
	return r;
}

static long path_op(int op, int dirfd, const char *path)
{
	char full[4096];
	if (__kosix_resolve(dirfd, path, full, sizeof full) < 0) return -ENAMETOOLONG;
	return __kosix_errno(KS2(op, full, strlen(full)), 0);
}

/* There are no symbolic links; only the usual way of finding the running
   program is answered, with the absolute path it was started from. */
static long do_readlink(const char *path, char *buf, size_t size)
{
	if (strcmp(path, "/proc/self/exe")) return -EINVAL;
	char full[PATH_MAX];
	if (__kosix_resolve(AT_FDCWD, program_invocation_name, full, sizeof full) < 0) return -ENAMETOOLONG;
	const char *exe = strncmp(full, "file:", 5) ? full : full + 5;
	size_t n = strlen(exe);
	if (n > size) n = size;
	memcpy(buf, exe, n);
	return n;
}

static long do_access(int dirfd, const char *path)
{
	struct kosix_stat k;
	return __kosix_stat_path(dirfd, path, &k) < 0 ? -ENOENT : 0;
}

static long dup_fd(int fd, long target, long min, int cloexec)
{
	if (target >= 0 && target != fd) __kosix_fd_closed(target);
	long r = fd_ret(KS3(K_DUP, fd, target, min));
	if (r >= 0) {
		__kosix_fd_dup(fd, r);
		__kosix_set_cloexec(r, cloexec);
	}
	return r;
}

static long do_fcntl(int fd, int cmd, long arg)
{
	switch (cmd) {
	case F_DUPFD:
	case F_DUPFD_CLOEXEC:
		return dup_fd(fd, -1L, arg, cmd == F_DUPFD_CLOEXEC);
	case F_SETFL:
		if (KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0) return -EBADF;
		__kosix_set_nonblock(fd, arg & O_NONBLOCK);
		return 0;
	case F_GETFL:
		if (KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0) return -EBADF;
		return O_RDWR | (__kosix_is_nonblock(fd) ? O_NONBLOCK : 0);
	case F_GETFD:
		if (KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0) return -EBADF;
		return __kosix_is_cloexec(fd) ? FD_CLOEXEC : 0;
	case F_SETFD:
		if (KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0) return -EBADF;
		__kosix_set_cloexec(fd, arg & FD_CLOEXEC);
		return 0;
	case F_SETLK:
	case F_SETLKW:
		return KS2(K_FSTAT, fd, &(struct kosix_stat){0}) < 0 ? -EBADF : 0;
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
		old->rlim_cur = res == RLIMIT_STACK ? 1UL << 20 : res == RLIMIT_NOFILE ? KOSIX_FD_MAX : RLIM_INFINITY;
		old->rlim_max = res == RLIMIT_NOFILE ? KOSIX_FD_MAX : RLIM_INFINITY;
	}
	return 0;
}

/* Edge-triggered epoll reports a readiness again only after the caller
   saw the fd drained. Like Linux callers (tokio) a short transfer counts:
   they stop there and wait for the next edge instead of retrying. */
static long drained(int fd, long r, unsigned long want)
{
	if (r == -EAGAIN || (r >= 0 && (unsigned long)r < want)) __kosix_note_drained(fd);
	return r;
}

static unsigned long iov_total(const struct iovec *iov, long n)
{
	unsigned long total = 0;
	for (long i = 0; i < n; i++) total += iov[i].iov_len;
	return total;
}

static unsigned long msg_total(const struct msghdr *m)
{
	return iov_total(m->msg_iov, m->msg_iovlen);
}

struct kosix_fault;
void __kosix_foreign_syscall(struct kosix_fault *f);

/* Once per process image: fork keeps the kernel's copy, exec clears it. */
static void claim_foreign_syscalls(void)
{
	static volatile int claimed;
	if (claimed) return;
	claimed = 1;
	KS1(K_FOREIGN_ENTRY, __kosix_foreign_syscall);
}

long __kosix_syscall(long n, long a, long b, long c, long d, long e, long f)
{
	claim_foreign_syscalls();
	switch (n) {
	case SYS_read:
		if (__kosix_is_eventfd(a)) return __kosix_eventfd_read(a, (void *)b, c);
		if (__kosix_is_packet(a)) return drained(a, __kosix_packet_read(a, (void *)b, c, 0), c);
		if (__kosix_would_block(a, POLLIN)) return drained(a, -EAGAIN, 0);
		return drained(a, fd_ret(KS3(K_READ, a, b, c)), c);
	case SYS_write:
		if (__kosix_is_eventfd(a)) return __kosix_eventfd_write(a, (const void *)b, c);
		if (__kosix_is_packet(a)) return __kosix_packet_write(a, (const void *)b, c);
		if (__kosix_would_block(a, POLLOUT)) return drained(a, -EAGAIN, 0);
		return drained(a, fd_ret(KS3(K_WRITE, a, b, c)), c);
	case SYS_epoll_create: return __kosix_epoll_create(0);
	case SYS_epoll_create1: return __kosix_epoll_create(a);
	case SYS_epoll_ctl: return __kosix_epoll_ctl(a, b, c, (void *)d);
	case SYS_epoll_wait:
	case SYS_epoll_pwait: return __kosix_epoll_wait(a, (void *)b, c, d);
	case SYS_eventfd: return __kosix_eventfd(a, 0);
	case SYS_eventfd2: return __kosix_eventfd(a, b);
	case SYS_socket: return __kosix_socket(a, b, c);
	case SYS_connect: return __kosix_connect(a, (const void *)b, c);
	case SYS_bind: return __kosix_bind(a, (const void *)b, c);
	case SYS_listen: return __kosix_listen(a, b);
	case SYS_accept: return drained(a, __kosix_accept(a, (void *)b, (void *)c, 0), 0);
	case SYS_accept4: return drained(a, __kosix_accept(a, (void *)b, (void *)c, d), 0);
	case SYS_sendto:
		if (__kosix_is_packet(a)) return __kosix_packet_write(a, (const void *)b, c);
		return drained(a, __kosix_sendto(a, (const void *)b, c, d, (const void *)e, f), c);
	case SYS_recvfrom:
		if (__kosix_is_packet(a)) return drained(a, __kosix_packet_read(a, (void *)b, c, d), c);
		return drained(a, __kosix_recvfrom(a, (void *)b, c, d, (void *)e, (void *)f), c);
	case SYS_sendmsg:
		if (__kosix_is_packet(a)) return __kosix_packet_send(a, (const void *)b);
		return drained(a, __kosix_sendmsg(a, (const void *)b, c), msg_total((const void *)b));
	case SYS_recvmsg:
		if (__kosix_is_packet(a)) return drained(a, __kosix_packet_recv(a, (void *)b, c), msg_total((const void *)b));
		return drained(a, __kosix_recvmsg(a, (void *)b, c), msg_total((const void *)b));
	case SYS_getsockname: return __kosix_getsockname(a, (void *)b, (void *)c);
	case SYS_getpeername: return __kosix_getpeername(a, (void *)b, (void *)c);
	case SYS_getsockopt: return __kosix_getsockopt(a, b, c, (void *)d, (void *)e);
	case SYS_setsockopt: return __kosix_setsockopt(a, b, c, (const void *)d, e);
	case SYS_pipe: return __kosix_pipe((int *)a, 0);
	case SYS_pipe2: return __kosix_pipe((int *)a, b);
	case SYS_socketpair: return __kosix_socketpair(a, b, (int *)d);
	case SYS_shutdown: return __kosix_shutdown(a, b);
	case SYS_readv: return drained(a, rw_vec(0, a, (const struct iovec *)b, c), iov_total((const void *)b, c));
	case SYS_writev: return drained(a, rw_vec(1, a, (const struct iovec *)b, c), iov_total((const void *)b, c));
	case SYS_pread64: return positional(0, a, (void *)b, c, d);
	case SYS_pwrite64: return positional(1, a, (void *)b, c, d);
	case SYS_open: return __kosix_open(AT_FDCWD, (const char *)a, b);
	case SYS_openat: return __kosix_open(a, (const char *)b, c);
	case SYS_creat: return __kosix_open(AT_FDCWD, (const char *)a, O_CREAT | O_WRONLY | O_TRUNC);
	case SYS_close:
		__kosix_fd_closed(a);
		return fd_ret(KS1(K_CLOSE, a));
	case SYS_memfd_create: return __kosix_memfd_create((const char *)a, b);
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
	case SYS_mkdir: return do_mkdir(AT_FDCWD, (const char *)a, b);
	case SYS_mkdirat: return do_mkdir(a, (const char *)b, c);
	case SYS_unlink:
	case SYS_rmdir: return path_op(K_UNLINK, AT_FDCWD, (const char *)a);
	case SYS_unlinkat: return path_op(K_UNLINK, a, (const char *)b);
	case SYS_rename: return do_rename(AT_FDCWD, (const char *)a, AT_FDCWD, (const char *)b);
	case SYS_renameat:
	case SYS_renameat2: return do_rename(a, (const char *)b, c, (const char *)d);
	case SYS_readlink: return do_readlink((const char *)a, (char *)b, c);
	case SYS_readlinkat: return do_readlink((const char *)b, (char *)c, d);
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
	case SYS_ftruncate:
		if (__kosix_is_memfd(a)) return __kosix_memfd_truncate(a, b);
		return fd_ret(KS2(K_FTRUNCATE, a, b));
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
	case SYS_chmod: return do_chmod(AT_FDCWD, (const char *)a, -1, b);
	case SYS_fchmod: return do_chmod(AT_FDCWD, 0, a, b);
	case SYS_fchmodat: return do_chmod(a, (const char *)b, -1, c);
	case SYS_chown:
	case SYS_lchown: return do_chown(AT_FDCWD, (const char *)a, -1, b, c);
	case SYS_fchown: return do_chown(AT_FDCWD, 0, a, b, c);
	case SYS_fchownat: return do_chown(a, (const char *)b, -1, c, d);
	case SYS_setuid: return set_ids(a, -1);
	case SYS_setgid: return set_ids(-1, a);
	case SYS_setreuid: return set_ids(b, -1);
	case SYS_setregid: return set_ids(-1, b);
	case SYS_setresuid: return set_ids(b, -1);
	case SYS_setresgid: return set_ids(-1, b);
	case SYS_setgroups: return set_groups(a, (const unsigned *)b);
	case SYS_utimensat:
	case SYS_utimes:
	case SYS_futimesat:
	case SYS_flock:
	case SYS_fadvise64:
	case SYS_madvise:
	case SYS_mlock:
	case SYS_munlock:
	case SYS_set_robust_list:
	case SYS_setpgid:
	case SYS_rt_sigreturn:
	case SYS_rt_sigsuspend:
	case SYS_setitimer:
	case SYS_alarm:
	case SYS_membarrier:
		return 0;
	case SYS_dup: return dup_fd(a, -1L, 0, 0);
	case SYS_dup2:
	case SYS_dup3:
		if (n == SYS_dup3 && a == b) return -EINVAL;
		return dup_fd(a, b, 0, n == SYS_dup3 && (c & O_CLOEXEC));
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
	case SYS_munmap:
		if (__kosix_memfd_unmap((void *)a, b)) return 0;
		__kosix_shared_sync((void *)a, b, 1);
		return KS2(K_VM_UNMAP, a, b) < 0 ? -EINVAL : 0;
	case SYS_msync:
		__kosix_shared_sync((void *)a, b, 0);
		return 0;
	case SYS_mremap: return KS2(K_VM_QUERY, a, b) == 1 ? -ENOMEM : -EFAULT;
	case SYS_rt_sigaction: return __kosix_sigaction(a, (const void *)b, (void *)c);
	case SYS_rt_sigprocmask:
		if (c) memset((void *)c, 0, d);
		return 0;
	case SYS_sigaltstack: return __kosix_sigaltstack((const stack_t *)a, (stack_t *)b);
	case SYS_brk: return 0;
	case SYS_arch_prctl:
		if (a == ARCH_SET_FS) return KS1(K_FS_BASE, b) < 0 ? -EINVAL : 0;
		if (a == ARCH_GET_FS) {
			*(uint64_t *)b = thread_pointer();
			return 0;
		}
		if (a == ARCH_SET_GS) return KS1(K_GS_BASE, b) < 0 ? -EINVAL : 0;
		if (a == ARCH_GET_GS) {
			*(uint64_t *)b = KS1(K_GS_BASE, -1L);
			return 0;
		}
		return -EINVAL;
	case SYS_set_thread_area: return KS1(K_FS_BASE, a) < 0 ? -EINVAL : 0;
	case SYS_set_tid_address: return KS1(K_THREAD_CLEAR_TID, a);
	case SYS_gettid: return KS0(K_GETTID);
	case SYS_getpid: return KS0(K_GETPID);
	case SYS_getppid: return KS0(K_GETPPID);
	case SYS_getpgid:
	case SYS_getsid:
	case SYS_getpgrp:
	case SYS_setsid: return KS0(K_GETPID);
	case SYS_getuid:
	case SYS_geteuid: return current_cred().uid;
	case SYS_getgid:
	case SYS_getegid: return current_cred().gid;
	case SYS_getresuid:
	case SYS_getresgid: {
		struct kosix_cred cr = current_cred();
		unsigned id = n == SYS_getresuid ? cr.uid : cr.gid;
		*(unsigned *)a = *(unsigned *)b = *(unsigned *)c = id;
		return 0;
	}
	case SYS_getgroups: return get_groups(a, (unsigned *)b);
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
	case SYS_getcpu:
		if (a) *(unsigned *)a = 0;
		if (b) *(unsigned *)b = 0;
		return 0;
	case SYS_sched_getaffinity: return do_affinity(b, (unsigned char *)c);
	case SYS_sched_setaffinity:
	case SYS_prctl: return 0;
	case SYS_getrlimit: return do_rlimit(a, (struct rlimit *)b);
	case SYS_prlimit64: return do_rlimit(b, (struct rlimit *)d);
	case SYS_setrlimit: return 0;
	case SYS_getrusage: return do_rusage(a, (struct rusage *)b);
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
	case SYS_futex: return do_futex((volatile int *)a, b, c, (void *)d, d);
	case SYS_wait4: return do_wait(a, (int *)b, c);
	case SYS_kill:
	case SYS_tkill:
	case SYS_tgkill: {
		long pid = n == SYS_tgkill ? b : a;
		int sig = n == SYS_tgkill ? c : b;
		if (sig == 0) return 0;
		if (n != SYS_kill && pid != KS0(K_GETTID) && sig != SIGKILL) return 0;
		if (pid == KS0(K_GETPID) || n != SYS_kill) KS1(K_EXIT, 128 + sig);
		return KS2(K_PROC_KILL, pid, 128 + sig) < 0 ? -ESRCH : 0;
	}
	case SYS_fork:
	case SYS_vfork: {
		long pid = KS0(K_FORK);
		return pid < 0 ? -EAGAIN : pid;
	}
	case SYS_execve: return __kosix_execve((const char *)a, (char *const *)b, (char *const *)c);
	case SYS_exit:
		KS1(K_THREAD_EXIT, a);
		for (;;) KS0(K_YIELD);
	case SYS_exit_group:
		KS1(K_EXIT, a);
		for (;;) KS0(K_YIELD);
	default:
		return -ENOSYS;
	}
}
