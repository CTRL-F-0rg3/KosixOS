#define _GNU_SOURCE
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/sysinfo.h>

#define GIB (1024UL * 1024 * 1024)
#define PAGE 4096

static sigjmp_buf g_escape;
static volatile void *g_fault_addr;
static volatile int g_signal;

static int check(const char *name, int ok)
{
	printf("  %s: %s\n", ok ? "OK  " : "BŁĄD", name);
	return ok ? 0 : 1;
}

static unsigned long free_ram(void)
{
	struct sysinfo info;
	sysinfo(&info);
	return info.freeram * info.mem_unit;
}

static void escape(int sig, siginfo_t *info, void *context)
{
	(void)context;
	g_signal = sig;
	g_fault_addr = info->si_addr;
	siglongjmp(g_escape, 1);
}

static void unlock_page(int sig, siginfo_t *info, void *context)
{
	(void)context;
	g_signal = sig;
	g_fault_addr = info->si_addr;
	void *page = (void *)((uintptr_t)info->si_addr & ~(uintptr_t)(PAGE - 1));
	mprotect(page, PAGE, PROT_READ | PROT_WRITE);
}

static void on(int sig, void (*handler)(int, siginfo_t *, void *))
{
	struct sigaction sa = {0};
	sa.sa_sigaction = handler;
	sa.sa_flags = SA_SIGINFO;
	sigaction(sig, &sa, 0);
}

static int large_reservation(void)
{
	unsigned long before = free_ram();
	char *area = mmap(0, 8 * GIB, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
	if (area == MAP_FAILED)
		return check("rezerwacja 8 GiB", 0);
	mprotect(area, 16 * PAGE, PROT_READ | PROT_WRITE);
	memset(area, 7, 16 * PAGE);
	unsigned long used = before - free_ram();
	int ok = area[16 * PAGE - 1] == 7 && used < 64UL * 1024 * 1024;
	munmap(area, 8 * GIB);
	return check("rezerwacja 8 GiB bez zużycia RAM", ok);
}

static int fault_and_retry(void)
{
	volatile char *page = mmap(0, PAGE, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
	on(SIGSEGV, unlock_page);
	g_signal = 0;
	page[10] = 42;
	int ok = g_signal == SIGSEGV && g_fault_addr == page + 10 && page[10] == 42;
	munmap((void *)page, PAGE);
	return check("SIGSEGV, mprotect w handlerze i ponowienie", ok);
}

static int null_pointer(void)
{
	on(SIGSEGV, escape);
	g_signal = 0;
	if (sigsetjmp(g_escape, 1) == 0) {
		volatile int *nothing = 0;
		*nothing = 1;
	}
	return check("dereferencja NULL daje SIGSEGV", g_signal == SIGSEGV && g_fault_addr == 0);
}

static int divide_by_zero(void)
{
	on(SIGFPE, escape);
	g_signal = 0;
	volatile int zero = 0;
	if (sigsetjmp(g_escape, 1) == 0)
		zero = 10 / zero;
	return check("dzielenie przez zero daje SIGFPE", g_signal == SIGFPE);
}

static void *fault_in_thread(void *arg)
{
	(void)arg;
	return (void *)(intptr_t)null_pointer();
}

static int thread_fault(void)
{
	pthread_t t;
	void *result;
	pthread_create(&t, 0, fault_in_thread, 0);
	pthread_join(t, &result);
	return check("sygnał w wątku pobocznym", result == 0);
}

static int main_stack_size(void)
{
	pthread_attr_t attr;
	size_t size = 0;
	void *base;
	pthread_getattr_np(pthread_self(), &attr);
	pthread_attr_getstack(&attr, &base, &size);
	return check("rozmiar stosu głównego wątku", size >= 1024 * 1024);
}

int main(void)
{
	int failures = 0;
	failures += large_reservation();
	failures += fault_and_retry();
	failures += null_pointer();
	failures += divide_by_zero();
	failures += thread_fault();
	failures += main_stack_size();
	printf(failures ? "sygnały: %d błędów\n" : "sygnały: wszystko działa\n", failures);
	return failures;
}
