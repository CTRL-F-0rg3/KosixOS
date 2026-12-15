#include <arpa/inet.h>
#include <errno.h>
#include <netdb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/socket.h>
#include <unistd.h>

static int check(const char *name, int ok)
{
	printf("  %s: %s\n", ok ? "OK  " : "BŁĄD", name);
	return ok ? 0 : 1;
}

static int resolve(const char *host, struct sockaddr_in *out)
{
	struct addrinfo hints = {.ai_family = AF_INET, .ai_socktype = SOCK_STREAM};
	struct addrinfo *list = 0;
	int r = getaddrinfo(host, "80", &hints, &list);
	if (r != 0) {
		printf("  getaddrinfo(%s): %s\n", host, gai_strerror(r));
		return 0;
	}
	memcpy(out, list->ai_addr, sizeof *out);
	freeaddrinfo(list);
	char text[INET_ADDRSTRLEN];
	printf("  %s -> %s\n", host, inet_ntop(AF_INET, &out->sin_addr, text, sizeof text));
	return 1;
}

static int send_all(int fd, const char *data, size_t len)
{
	while (len > 0) {
		ssize_t n = send(fd, data, len, 0);
		if (n <= 0) return 0;
		data += n;
		len -= n;
	}
	return 1;
}

static long fetch(const struct sockaddr_in *addr, const char *host, const char *path, int show)
{
	int fd = socket(AF_INET, SOCK_STREAM, 0);
	if (fd < 0) return -1;
	if (connect(fd, (const struct sockaddr *)addr, sizeof *addr) != 0) {
		printf("  connect: %s\n", strerror(errno));
		close(fd);
		return -1;
	}
	char request[512];
	int len = snprintf(request, sizeof request, "GET %s HTTP/1.0\r\nHost: %s\r\nUser-Agent: KosixOS-test-net\r\nConnection: close\r\n\r\n", path, host);
	if (!send_all(fd, request, len)) {
		close(fd);
		return -1;
	}
	char buf[4096];
	long total = 0;
	ssize_t n;
	while ((n = recv(fd, buf, sizeof buf, 0)) > 0) {
		if (show) fwrite(buf, 1, n, stdout);
		total += n;
	}
	close(fd);
	return total;
}

static int loopback_server(void)
{
	struct sockaddr_in local = {.sin_family = AF_INET, .sin_port = htons(8099), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
	int server = socket(AF_INET, SOCK_STREAM, 0);
	if (server < 0 || bind(server, (struct sockaddr *)&local, sizeof local) != 0 || listen(server, 4) != 0) return 0;
	int client = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
	int r = connect(client, (struct sockaddr *)&local, sizeof local);
	if (r != 0 && errno != EINPROGRESS) return 0;
	int ep = epoll_create1(EPOLL_CLOEXEC);
	struct epoll_event ev = {.events = EPOLLIN, .data.fd = server};
	epoll_ctl(ep, EPOLL_CTL_ADD, server, &ev);
	struct epoll_event got;
	if (epoll_wait(ep, &got, 1, 3000) != 1 || got.data.fd != server) return 0;
	struct sockaddr_in peer;
	socklen_t plen = sizeof peer;
	int conn = accept(server, (struct sockaddr *)&peer, &plen);
	if (conn < 0) return 0;
	ev = (struct epoll_event){.events = EPOLLIN | EPOLLET, .data.fd = conn};
	epoll_ctl(ep, EPOLL_CTL_ADD, conn, &ev);
	if (!send_all(client, "ping", 4)) return 0;
	if (epoll_wait(ep, &got, 1, 3000) != 1 || got.data.fd != conn) return 0;
	char buf[8] = {0};
	if (recv(conn, buf, sizeof buf, 0) != 4 || memcmp(buf, "ping", 4) != 0) return 0;
	send_all(conn, "pong", 4);
	int tries = 300;
	ssize_t n;
	while ((n = recv(client, buf, sizeof buf, 0)) < 0 && errno == EAGAIN && tries--) usleep(10000);
	int ok = n == 4 && memcmp(buf, "pong", 4) == 0;
	close(conn);
	close(client);
	close(server);
	close(ep);
	return ok;
}

static int eventfd_works(void)
{
	int efd = eventfd(0, EFD_NONBLOCK);
	int ep = epoll_create1(0);
	struct epoll_event ev = {.events = EPOLLIN | EPOLLET, .data.u64 = 42}, got;
	epoll_ctl(ep, EPOLL_CTL_ADD, efd, &ev);
	uint64_t v = 0;
	int empty = read(efd, &v, 8) < 0 && errno == EAGAIN && epoll_wait(ep, &got, 1, 0) == 0;
	v = 3;
	write(efd, &v, 8);
	write(efd, &v, 8);
	int woke = epoll_wait(ep, &got, 1, 1000) == 1 && got.data.u64 == 42;
	int value = read(efd, &v, 8) == 8 && v == 6;
	close(ep);
	close(efd);
	return empty && woke && value;
}

int main(int argc, char **argv)
{
	const char *host = argc > 1 ? argv[1] : "example.com";
	const char *path = argc > 2 ? argv[2] : "/";
	int show = argc > 1;
	int failed = 0;
	printf("test sieci (TCP, UDP, DNS)\n");

	int tcp = socket(AF_INET, SOCK_STREAM, 0);
	failed += check("socket(AF_INET, SOCK_STREAM)", tcp >= 0);
	if (tcp >= 0) close(tcp);
	int udp = socket(AF_INET, SOCK_DGRAM, 0);
	failed += check("socket(AF_INET, SOCK_DGRAM)", udp >= 0);
	if (udp >= 0) close(udp);
	failed += check("socket(AF_INET6) odrzucony", socket(AF_INET6, SOCK_STREAM, 0) < 0 && errno == EAFNOSUPPORT);

	failed += check("eventfd + epoll (edge-triggered)", eventfd_works());
	failed += check("TCP przez loopback: listen/accept/epoll", loopback_server());

	struct sockaddr_in addr;
	int resolved = resolve(host, &addr);
	failed += check("DNS (getaddrinfo)", resolved);
	if (resolved) {
		long got = fetch(&addr, host, path, show);
		if (!show) printf("  pobrano %ld bajtów z http://%s%s\n", got, host, path);
		failed += check("HTTP GET przez TCP", got > 0);
	}
	printf(failed ? "%d testów nie przeszło\n" : "wszystkie testy przeszły\n", failed);
	return failed != 0;
}
