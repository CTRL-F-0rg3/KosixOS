#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include "kosix_impl.h"

#define BLOCK_CAP 65536
#define PT_INTERP 3
#define INTERP_MAX 256

static long read_image(const char *path, void **out, size_t *size)
{
	long fd = __kosix_open(AT_FDCWD, path, O_RDONLY);
	if (fd < 0) return fd;
	struct kosix_stat st = {0};
	long r = KS2(K_FSTAT, fd, &st);
	if (r < 0 || st.kind != KIND_FILE || st.size < 4) {
		KS1(K_CLOSE, fd);
		__kosix_fd_closed(fd);
		return r < 0 ? __kosix_errno(r, 1) : -EACCES;
	}
	long va = KS3(K_VM_MAP, 0, st.size, 3);
	if (va < 0) {
		KS1(K_CLOSE, fd);
		__kosix_fd_closed(fd);
		return -ENOMEM;
	}
	size_t got = 0;
	while (got < st.size) {
		long n = KS3(K_READ, fd, va + got, st.size - got);
		if (n <= 0) break;
		got += n;
	}
	KS1(K_CLOSE, fd);
	__kosix_fd_closed(fd);
	if (got != st.size || memcmp((void *)va, "\177ELF", 4)) {
		KS2(K_VM_UNMAP, va, st.size);
		return got != st.size ? -EIO : -ENOEXEC;
	}
	*out = (void *)va;
	*size = st.size;
	return 0;
}

static int find_interpreter(const unsigned char *elf, size_t size, char *out)
{
	uint64_t phoff;
	uint16_t phentsize, phnum;
	if (size < 64 || elf[4] != 2) return 0;
	memcpy(&phoff, elf + 32, 8);
	memcpy(&phentsize, elf + 54, 2);
	memcpy(&phnum, elf + 56, 2);
	for (uint16_t i = 0; i < phnum; i++) {
		size_t at = phoff + (size_t)i * phentsize;
		if (at + 56 > size) return 0;
		uint32_t type;
		uint64_t offset, length;
		memcpy(&type, elf + at, 4);
		if (type != PT_INTERP) continue;
		memcpy(&offset, elf + at + 8, 8);
		memcpy(&length, elf + at + 32, 8);
		if (length == 0 || length >= INTERP_MAX || offset + length > size) return 0;
		memcpy(out, elf + offset, length);
		out[length] = 0;
		return 1;
	}
	return 0;
}

static int put(char *block, size_t *pos, const char *s)
{
	size_t n = strlen(s) + 1;
	if (*pos + n > BLOCK_CAP) return -E2BIG;
	memcpy(block + *pos, s, n);
	*pos += n;
	return 0;
}

static long build_block(char *block, size_t *len, char *const argv[], char *const envp[], const char *cwd)
{
	uint32_t argc = 0, envc = 0;
	size_t pos = 8;
	for (; argv && argv[argc]; argc++) {
		if (put(block, &pos, argv[argc]) < 0) return -E2BIG;
	}
	for (size_t i = 0; envp && envp[i]; i++) {
		if (!strncmp(envp[i], "PWD=", 4)) continue;
		if (put(block, &pos, envp[i]) < 0) return -E2BIG;
		envc++;
	}
	if (pos + 4 + strlen(cwd) + 1 > BLOCK_CAP) return -E2BIG;
	memcpy(block + pos, "PWD=", 4);
	strcpy(block + pos + 4, cwd);
	pos += 4 + strlen(cwd) + 1;
	envc++;
	memcpy(block, &argc, 4);
	memcpy(block + 4, &envc, 4);
	*len = pos;
	return 0;
}

struct launch {
	const int *fds;
	const char *cwd;
	int replace;
};

static long start_image(void *image, size_t size, char *const argv[], char *const envp[], const struct launch *how)
{
	long block = KS3(K_VM_MAP, 0, BLOCK_CAP, 3);
	if (block < 0) {
		KS2(K_VM_UNMAP, image, size);
		return -ENOMEM;
	}
	size_t len;
	long r = build_block((char *)block, &len, argv, envp, how->cwd);
	if (r == 0 && how->replace) {
		__kosix_close_on_exec();
		r = KS4(K_EXEC, image, size, block, len);
	} else if (r == 0) {
		r = KS6(K_PROC_SPAWN, image, size, block, len, how->fds, KOSIX_FD_MAX);
	}
	if (r == -11) r = -E2BIG;
	else if (r == -6) r = -EAGAIN;
	else if (r < 0) r = r == -3 ? -ENOMEM : -ENOEXEC;
	KS2(K_VM_UNMAP, block, BLOCK_CAP);
	KS2(K_VM_UNMAP, image, size);
	return r;
}

static long start_path(const char *path, char *const argv[], char *const envp[], const struct launch *how)
{
	void *image;
	size_t size;
	long r = read_image(path, &image, &size);
	if (r < 0) return r;
	char interp[INTERP_MAX];
	if (!find_interpreter(image, size, interp)) {
		const char *const fallback[] = {path, 0};
		return start_image(image, size, argv && argv[0] ? argv : (char *const *)fallback, envp, how);
	}
	KS2(K_VM_UNMAP, image, size);
	size_t argc = 0;
	while (argv && argv[argc]) argc++;
	char *args[argc + 3];
	size_t n = 0;
	args[n++] = interp;
	args[n++] = (char *)path;
	for (size_t i = 1; i < argc; i++) args[n++] = argv[i];
	args[n] = 0;
	r = read_image(interp, &image, &size);
	if (r < 0) return r;
	return start_image(image, size, args, envp, how);
}

long __kosix_spawn_cwd(const char *path, char *const argv[], char *const envp[], const int fds[KOSIX_FD_MAX], const char *cwd)
{
	int inherited[KOSIX_FD_MAX];
	if (!fds) {
		__kosix_inherited_fds(inherited);
		fds = inherited;
	}
	struct launch how = {fds, cwd, 0};
	return start_path(path, argv, envp, &how);
}

long __kosix_spawn_path(const char *path, char *const argv[], char *const envp[], const int fds[KOSIX_FD_MAX])
{
	return __kosix_spawn_cwd(path, argv, envp, fds, __kosix_cwd());
}

static long run_and_exit(const char *path, char *const argv[], char *const envp[])
{
	long pid = __kosix_spawn_path(path, argv, envp, 0);
	if (pid < 0) return pid;
	int32_t code = 0;
	while (KS3(K_PROC_WAIT, pid, &code, 0) == -6) {
	}
	KS1(K_EXIT, code);
	for (;;) KS0(K_YIELD);
}

long __kosix_execve(const char *path, char *const argv[], char *const envp[])
{
	struct launch how = {0, __kosix_cwd(), 1};
	long r = start_path(path, argv, envp, &how);
	return r == -EAGAIN ? run_and_exit(path, argv, envp) : r;
}
