#define _GNU_SOURCE
#include <errno.h>
#include <dirent.h>
#include <stddef.h>
#include <string.h>
#include "kosix_impl.h"

struct linux_dirent64 {
	uint64_t d_ino;
	int64_t d_off;
	unsigned short d_reclen;
	unsigned char d_type;
	char d_name[];
};

static unsigned char g_stage[KOSIX_FD_MAX];
static int64_t g_index[KOSIX_FD_MAX];

void __kosix_dir_reset(int fd)
{
	if (fd >= 0 && fd < KOSIX_FD_MAX) {
		g_stage[fd] = 0;
		g_index[fd] = 0;
	}
}

static uint64_t name_ino(const char *s, size_t n)
{
	uint64_t h = 1469598103934665603ULL;
	for (size_t i = 0; i < n; i++) h = (h ^ (unsigned char)s[i]) * 1099511628211ULL;
	return h ? h : 1;
}

static size_t emit(char *buf, size_t cap, size_t pos, const char *name, size_t n, unsigned char type, int64_t off)
{
	size_t len = (offsetof(struct linux_dirent64, d_name) + n + 1 + 7) & ~(size_t)7;
	if (pos + len > cap) return 0;
	struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + pos);
	d->d_ino = name_ino(name, n);
	d->d_off = off;
	d->d_reclen = len;
	d->d_type = type;
	memcpy(d->d_name, name, n);
	d->d_name[n] = 0;
	return len;
}

long __kosix_getdents(int fd, void *out, size_t cap)
{
	if (fd < 0 || fd >= KOSIX_FD_MAX) return -EBADF;
	struct kosix_stat st = {0};
	long r = KS2(K_FSTAT, fd, &st);
	if (r < 0) return __kosix_errno(r, 1);
	if (st.kind != KIND_DIR) return -ENOTDIR;
	char *buf = out;
	size_t pos = 0;
	while (g_stage[fd] < 2) {
		size_t n = emit(buf, cap, pos, "..", g_stage[fd] + 1, DT_DIR, ++g_index[fd]);
		if (!n) return pos ? (long)pos : -EINVAL;
		pos += n;
		g_stage[fd]++;
	}
	char chunk[1024];
	for (;;) {
		long got = KS3(K_READ, fd, chunk, sizeof chunk);
		if (got < 0) return pos ? (long)pos : __kosix_errno(got, 1);
		if (got == 0) return pos;
		long used = 0;
		while (used < got) {
			char *nl = memchr(chunk + used, '\n', got - used);
			if (!nl && got < (long)sizeof chunk) nl = chunk + got;
			if (!nl) break;
			size_t len = nl - (chunk + used);
			const char *name = chunk + used;
			unsigned char type = DT_REG;
			if (len > 0 && name[len - 1] == '/') {
				len--;
				type = DT_DIR;
			}
			if (len > 0) {
				size_t n = emit(buf, cap, pos, name, len, type, g_index[fd] + 1);
				if (!n) {
					KS3(K_SEEK, fd, used - got, 1);
					return pos ? (long)pos : -EINVAL;
				}
				pos += n;
				g_index[fd]++;
			}
			used = nl - chunk + 1;
		}
		if (used < got) {
			if (used == 0 && got == (long)sizeof chunk) return pos ? (long)pos : -ENAMETOOLONG;
			KS3(K_SEEK, fd, used - got, 1);
		}
	}
}
