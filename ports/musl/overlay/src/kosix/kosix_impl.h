#ifndef KOSIX_IMPL_H
#define KOSIX_IMPL_H

#include <stddef.h>
#include <stdint.h>

enum {
	K_EXIT = 0,
	K_YIELD = 1,
	K_DEBUG_WRITE = 2,
	K_GETPID = 3,
	K_GETTID = 4,
	K_SLEEP_NS = 5,
	K_TIME_NS = 6,
	K_VM_MAP = 7,
	K_VM_UNMAP = 8,
	K_VM_PROTECT = 9,
	K_PROC_SPAWN = 10,
	K_PROC_WAIT = 11,
	K_PROC_KILL = 12,
	K_THREAD_CREATE = 13,
	K_THREAD_EXIT = 14,
	K_CLOCK_REALTIME = 38,
	K_SYSINFO = 39,
	K_PROC_INFO = 43,
	K_SCHED_GET = 71,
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
	K_FUTEX_WAIT = 77,
	K_FUTEX_WAKE = 78,
	K_THREAD_CLEAR_TID = 79,
	K_FORK = 80,
	K_EXEC = 81,
	K_VM_QUERY = 82,
	K_FAULT_ENTRY = 83,
	K_FAULT_RETURN = 84,
	K_PREAD = 85,
	K_PWRITE = 86,
	K_CRED_GET = 87,
	K_CRED_SET = 88,
	K_GETPPID = 89,
	K_FOREIGN_ENTRY = 90,
	K_FD_PASS = 96,
	K_GS_BASE = 97,
};

enum {
	KE_AGAIN = -6,
	KE_FAULT = -8,
	KE_TIMEDOUT = -9,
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
	KIND_FIFO = 4,
	KIND_SOCKET = 5,
};

#define KCALL_POLL 0x4B50
#define KCALL_CHMOD 0x4B01
#define KCALL_CHOWN 0x4B02
#define KOSIX_FD_MAX 256

struct kosix_stat {
	uint32_t kind;
	uint32_t mode;
	uint64_t size;
	uint64_t mtime;
	uint64_t ctime;
	uint64_t ino;
	uint32_t nlink;
	uint32_t owner; /* uid | gid << 16 */
};

#define KOSIX_GROUPS 16

struct kosix_cred {
	uint32_t uid;
	uint32_t gid;
	uint32_t ngroups;
	uint32_t groups[KOSIX_GROUPS];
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
#define KS6(n, a, b, c, d, e, f) __kraw(n, (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), (long)(f))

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
void __kosix_set_nonblock(int fd, int on);
int __kosix_is_nonblock(int fd);
int __kosix_would_block(int fd, int events);

struct sockaddr;
struct msghdr;
long __kosix_socket(int domain, int type, int protocol);
long __kosix_connect(int fd, const struct sockaddr *sa, unsigned len);
long __kosix_bind(int fd, const struct sockaddr *sa, unsigned len);
long __kosix_sendto(int fd, const void *buf, unsigned long len, int flags, const struct sockaddr *sa, unsigned salen);
long __kosix_recvfrom(int fd, void *buf, unsigned long len, int flags, struct sockaddr *sa, unsigned *salen);
long __kosix_sendmsg(int fd, const struct msghdr *msg, int flags);
long __kosix_recvmsg(int fd, struct msghdr *msg, int flags);
long __kosix_getsockname(int fd, struct sockaddr *sa, unsigned *len);
long __kosix_getpeername(int fd, struct sockaddr *sa, unsigned *len);
long __kosix_getsockopt(int fd, int level, int opt, void *val, unsigned *len);
long __kosix_setsockopt(int fd, int level, int opt, const void *val, unsigned len);
long __kosix_shutdown(int fd, int how);
void __kosix_set_cloexec(int fd, int on);
int __kosix_is_cloexec(int fd);
void __kosix_close_on_exec(void);
long __kosix_pipe(int fds[2], int flags);
long __kosix_socketpair(int domain, int type, int fds[2]);
struct k_sigaction;
long __kosix_sigaction(int sig, const struct k_sigaction *act, struct k_sigaction *old);
int __kosix_shared_remember(void *start, size_t length, int fd, long offset);
void __kosix_shared_sync(void *start, size_t length, int forget);
long __kosix_poll(void *fds, unsigned long n, long timeout_ms);
long __kosix_select(int n, void *rfds, void *wfds, void *efds, long timeout_ms);
/* fds[i] is the parent descriptor the child gets as i, -1 for none; a null
   fds passes on every descriptor not marked close-on-exec. */
long __kosix_spawn_cwd(const char *path, char *const argv[], char *const envp[], const int fds[KOSIX_FD_MAX], const char *cwd);
long __kosix_spawn_path(const char *path, char *const argv[], char *const envp[], const int fds[KOSIX_FD_MAX]);
void __kosix_inherited_fds(int fds[KOSIX_FD_MAX]);
long __kosix_execve(const char *path, char *const argv[], char *const envp[]);
const char *__kosix_cwd(void);
struct epoll_event;
void __kosix_note_drained(int fd);
long __kosix_epoll_create(int flags);
long __kosix_epoll_ctl(int epfd, int op, int fd, struct epoll_event *ev);
long __kosix_epoll_wait(int epfd, struct epoll_event *out, int max, long timeout_ms);
void __kosix_epoll_closed(int fd);
void __kosix_epoll_dup(int from, int to);
long __kosix_memfd_create(const char *name, unsigned flags);
int __kosix_is_memfd(int fd);
void __kosix_memfd_dup(int from, int to);
void __kosix_memfd_closed(int fd);
long __kosix_memfd_truncate(int fd, long size);
long __kosix_memfd_size(int fd);
long __kosix_memfd_map(int fd, size_t length, long offset);
int __kosix_memfd_unmap(void *address, size_t length);
struct msghdr;
#define UNIX_NAME_MARK 01000
typedef struct sigaltstack stack_t;
long __kosix_sigaltstack(const stack_t *ss, stack_t *old);
long __kosix_fd_park(int fd);
long __kosix_fd_claim(long token);
int __kosix_is_pipe(int fd);
long __kosix_unix_socket(int type);
long __kosix_unix_bind(int fd, const struct sockaddr *sa, unsigned len);
long __kosix_unix_connect(int fd, const struct sockaddr *sa, unsigned len);
long __kosix_unix_listen(int fd);
long __kosix_unix_accept(int fd, struct sockaddr *sa, unsigned *len, int flags);
long __kosix_unix_sendmsg(int fd, const struct msghdr *msg, int flags);
long __kosix_unix_recvmsg(int fd, struct msghdr *msg, int flags);
void __kosix_packet_mark(int a, int b, long pipe);
int __kosix_is_packet(int fd);
void __kosix_packet_dup(int from, int to);
void __kosix_packet_closed(int fd);
long __kosix_packet_send(int fd, const struct msghdr *msg);
long __kosix_packet_recv(int fd, struct msghdr *msg, int flags);
long __kosix_packet_write(int fd, const void *data, size_t length);
long __kosix_packet_read(int fd, void *data, size_t length, int flags);
long __kosix_eventfd(unsigned initial, int flags);
int __kosix_is_eventfd(int fd);
long __kosix_eventfd_read(int fd, void *buf, unsigned long len);
long __kosix_eventfd_write(int fd, const void *buf, unsigned long len);
long __kosix_listen(int fd, int backlog);
long __kosix_accept(int fd, struct sockaddr *sa, unsigned *len, int flags);
long __kosix_chdir(const char *path);

#endif
