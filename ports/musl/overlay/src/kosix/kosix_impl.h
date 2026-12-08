#ifndef KOSIX_IMPL_H
#define KOSIX_IMPL_H

#include <stddef.h>
#include <stdint.h>

enum {
	K_EXIT = 0,
	K_YIELD = 1,
	K_DEBUG_WRITE = 2,
	K_GETPID = 3,
	K_SLEEP_NS = 5,
	K_TIME_NS = 6,
	K_VM_MAP = 7,
	K_VM_UNMAP = 8,
	K_VM_PROTECT = 9,
	K_PROC_SPAWN = 10,
	K_PROC_WAIT = 11,
	K_PROC_KILL = 12,
	K_CLOCK_REALTIME = 38,
	K_SYSINFO = 39,
	K_PROC_INFO = 43,
	K_SCHEME_LIST = 47,
	K_OPEN = 48,
	K_READ = 49,
	K_WRITE = 50,
	K_SEEK = 51,
	K_CLOSE = 52,
	K_FSTAT = 53,
	K_FSYNC = 54,
	K_UNLINK = 55,
	K_MKDIR = 56,
	K_RENAME = 57,
	K_DUP = 58,
	K_SCHEME_FD = 59,
	K_FCALL = 60,
	K_FTRUNCATE = 61,
	K_FS_BASE = 62,
};

enum {
	KO_READ = 1,
	KO_WRITE = 2,
	KO_CREATE = 4,
	KO_TRUNC = 8,
	KO_APPEND = 16,
	KO_DIR = 32,
	KO_STAT = 64,
	KO_EXCL = 128,
};

enum {
	KIND_FILE = 1,
	KIND_DIR = 2,
	KIND_CHAR = 3,
};

#define KCALL_POLL 0x4B50
#define KOSIX_FD_MAX 64

struct kosix_stat {
	uint32_t kind;
	uint32_t mode;
	uint64_t size;
	uint64_t mtime;
	uint64_t ctime;
	uint64_t ino;
	uint32_t nlink;
	uint32_t pad;
};

struct kosix_poll {
	int32_t events;
	int32_t timeout_ms;
};

static inline long __kraw(long n, long a, long b, long c, long d, long e, long f)
{
	unsigned long ret;
	register long r10 __asm__("r10") = d;
	register long r8 __asm__("r8") = e;
	register long r9 __asm__("r9") = f;
	__asm__ __volatile__ ("syscall" : "=a"(ret) : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9) : "rcx", "r11", "memory");
	return ret;
}

#define KS0(n) __kraw(n, 0, 0, 0, 0, 0, 0)
#define KS1(n, a) __kraw(n, (long)(a), 0, 0, 0, 0, 0)
#define KS2(n, a, b) __kraw(n, (long)(a), (long)(b), 0, 0, 0, 0)
#define KS3(n, a, b, c) __kraw(n, (long)(a), (long)(b), (long)(c), 0, 0, 0)
#define KS4(n, a, b, c, d) __kraw(n, (long)(a), (long)(b), (long)(c), (long)(d), 0, 0)
#define KS5(n, a, b, c, d, e) __kraw(n, (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), 0)

long __kosix_errno(long r, int fd_op);
int __kosix_resolve(int dirfd, const char *path, char *out, size_t cap);
long __kosix_open(int dirfd, const char *path, int flags);
long __kosix_stat_path(int dirfd, const char *path, struct kosix_stat *st);
long __kosix_getdents(int fd, void *buf, size_t len);
void __kosix_fd_closed(int fd);
void __kosix_fd_dup(int from, int to);
void __kosix_dir_reset(int fd);
long __kosix_fchdir(int fd);
long __kosix_ioctl(int fd, unsigned long req, void *arg);
long __kosix_poll(void *fds, unsigned long n, long timeout_ms);
long __kosix_select(int n, void *rfds, void *wfds, void *efds, long timeout_ms);
long __kosix_spawn_cwd(const char *path, char *const argv[], char *const envp[], const int stdio[3], const char *cwd);
long __kosix_spawn_path(const char *path, char *const argv[], char *const envp[], const int stdio[3]);
long __kosix_execve(const char *path, char *const argv[], char *const envp[]);
const char *__kosix_cwd(void);
long __kosix_chdir(const char *path);

#endif
