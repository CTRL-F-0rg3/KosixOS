#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#define BULK (1024 * 1024)

static int check(const char *name, int ok)
{
	printf("  %s: %s\n", ok ? "OK  " : "BŁĄD", name);
	return ok ? 0 : 1;
}

static void *write_bulk(void *arg)
{
	int fd = *(int *)arg;
	unsigned char chunk[4096];
	for (int sent = 0; sent < BULK; sent += sizeof chunk) {
		for (size_t i = 0; i < sizeof chunk; i++)
			chunk[i] = (unsigned char)(sent + i);
		write(fd, chunk, sizeof chunk);
	}
	close(fd);
	return NULL;
}

static int simple_roundtrip(void)
{
	int fds[2];
	char buf[16] = {0};
	if (pipe(fds) != 0)
		return check("pipe()", 0);
	write(fds[1], "witaj", 5);
	ssize_t n = read(fds[0], buf, sizeof buf);
	close(fds[0]);
	close(fds[1]);
	return check("zapis i odczyt", n == 5 && memcmp(buf, "witaj", 5) == 0);
}

static int bulk_between_threads(void)
{
	int fds[2];
	pipe(fds);
	pthread_t writer;
	pthread_create(&writer, NULL, write_bulk, &fds[1]);
	unsigned char buf[3000];
	long total = 0;
	int intact = 1;
	ssize_t n;
	while ((n = read(fds[0], buf, sizeof buf)) > 0) {
		for (ssize_t i = 0; i < n; i++)
			if (buf[i] != (unsigned char)(total + i))
				intact = 0;
		total += n;
	}
	pthread_join(writer, NULL);
	close(fds[0]);
	return check("1 MiB między wątkami i EOF", total == BULK && intact);
}

static int nonblocking_and_poll(void)
{
	int fds[2];
	pipe2(fds, O_NONBLOCK);
	char c;
	int failures = check("O_NONBLOCK daje EAGAIN", read(fds[0], &c, 1) == -1 && errno == EAGAIN);
	struct pollfd p = {fds[0], POLLIN, 0};
	failures += check("poll bez danych", poll(&p, 1, 50) == 0);
	write(fds[1], "x", 1);
	failures += check("poll z danymi", poll(&p, 1, 50) == 1 && (p.revents & POLLIN));
	close(fds[0]);
	errno = 0;
	failures += check("EPIPE bez czytelnika", write(fds[1], "y", 1) == -1 && errno == EPIPE);
	close(fds[1]);
	return failures;
}

static int process_output(void)
{
	FILE *child = popen("echo z procesu potomnego", "r");
	if (!child)
		return check("popen()", 0);
	char line[64] = {0};
	fgets(line, sizeof line, child);
	int status = pclose(child);
	return check("popen() i potok do procesu", strncmp(line, "z procesu potomnego", 19) == 0 && status == 0);
}

int main(void)
{
	int failures = 0;
	failures += simple_roundtrip();
	failures += bulk_between_threads();
	failures += nonblocking_and_poll();
	failures += process_output();
	printf(failures ? "potoki: %d błędów\n" : "potoki: wszystko działa\n", failures);
	return failures;
}
