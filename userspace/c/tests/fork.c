#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

#define SELF "/usr/bin/test-fork"

static int g_value = 1;

static int check(const char *name, int ok)
{
	printf("  %s: %s\n", ok ? "OK  " : "BŁĄD", name);
	return ok ? 0 : 1;
}

static int exit_status(pid_t pid)
{
	int status = 0;
	if (waitpid(pid, &status, 0) != pid || !WIFEXITED(status))
		return -1;
	return WEXITSTATUS(status);
}

static int separate_memory(void)
{
	pid_t pid = fork();
	if (pid == 0) {
		g_value = 42;
		_exit(g_value == 42 ? 7 : 1);
	}
	int status = exit_status(pid);
	return check("osobna pamięć i kod wyjścia", pid > 0 && status == 7 && g_value == 1);
}

static int shared_pipe(void)
{
	int fds[2];
	if (pipe(fds) != 0)
		return check("pipe()", 0);
	pid_t pid = fork();
	if (pid == 0) {
		close(fds[0]);
		write(fds[1], "dziecko", 7);
		_exit(0);
	}
	close(fds[1]);
	char buf[16] = {0};
	ssize_t n = read(fds[0], buf, sizeof buf);
	ssize_t end = read(fds[0], buf + 7, sizeof buf - 7);
	close(fds[0]);
	exit_status(pid);
	return check("potok między rodzicem a dzieckiem", n == 7 && end == 0 && !memcmp(buf, "dziecko", 7));
}

static ssize_t read_all(int fd, char *buf, size_t cap)
{
	size_t got = 0;
	ssize_t n;
	while (got < cap && (n = read(fd, buf + got, cap - got)) > 0)
		got += n;
	return got;
}

static pid_t start(const char *path, int report, int output)
{
	pid_t pid = fork();
	if (pid != 0)
		return pid;
	dup2(output, 1);
	char *const argv[] = {(char *)path, "dziecko", 0};
	execv(path, argv);
	int err = errno;
	write(report, &err, sizeof err);
	_exit(127);
}

static int exec_replaces_child(void)
{
	int report[2], output[2];
	if (pipe2(report, O_CLOEXEC) != 0 || pipe(output) != 0)
		return check("pipe2()", 0);
	pid_t pid = start(SELF, report[1], output[1]);
	close(report[1]);
	close(output[1]);
	int err = 0;
	ssize_t failed = read(report[0], &err, sizeof err);
	char line[32] = {0};
	read_all(output[0], line, sizeof line - 1);
	close(report[0]);
	close(output[0]);
	int status = exit_status(pid);
	return check("exec z potokiem CLOEXEC", failed == 0 && !strcmp(line, "z exec\n") && status == 3);
}

static int exec_reports_error(void)
{
	int report[2], output[2];
	if (socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, report) != 0 || pipe(output) != 0)
		return check("socketpair()", 0);
	pid_t pid = start("/brak/takiego/programu", report[1], output[1]);
	close(report[1]);
	close(output[1]);
	int err = 0;
	ssize_t n = read(report[0], &err, sizeof err);
	close(report[0]);
	close(output[0]);
	int status = exit_status(pid);
	return check("błąd exec wraca przez socketpair", n == sizeof err && err == ENOENT && status == 127);
}

int main(int argc, char **argv)
{
	if (argc > 1 && !strcmp(argv[1], "dziecko")) {
		printf("z exec\n");
		return 3;
	}
	int failures = 0;
	failures += separate_memory();
	failures += shared_pipe();
	failures += exec_replaces_child();
	failures += exec_reports_error();
	printf(failures ? "fork: %d błędów\n" : "fork: wszystko działa\n", failures);
	return failures;
}
