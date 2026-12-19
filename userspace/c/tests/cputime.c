#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>
#include <sys/resource.h>

#define SPIN_NS 300000000ULL

static uint64_t clock_ns(clockid_t clock)
{
	struct timespec ts;
	if (clock_gettime(clock, &ts) != 0) return 0;
	return (uint64_t)ts.tv_sec * 1000000000ULL + ts.tv_nsec;
}

static void spin(uint64_t ns)
{
	uint64_t end = clock_ns(CLOCK_MONOTONIC) + ns;
	while (clock_ns(CLOCK_MONOTONIC) < end) {
	}
}

static volatile int spinner_ready;
static volatile int spinner_stop;

static void *spinner(void *arg)
{
	(void)arg;
	spin(SPIN_NS);
	spinner_ready = 1;
	while (!spinner_stop) {
	}
	return NULL;
}

static void *sleeper(void *arg)
{
	(void)arg;
	usleep(300000);
	return NULL;
}

static int check(const char *name, int ok)
{
	printf("  %s: %s\n", ok ? "OK  " : "BŁĄD", name);
	return ok ? 0 : 1;
}

int main(void)
{
	int failures = 0;

	uint64_t before = clock_ns(CLOCK_THREAD_CPUTIME_ID);
	spin(SPIN_NS);
	uint64_t used = clock_ns(CLOCK_THREAD_CPUTIME_ID) - before;
	failures += check("czas CPU wątku rośnie przy pracy", used > SPIN_NS / 2);

	pthread_t idle;
	clockid_t idle_clock;
	pthread_create(&idle, NULL, sleeper, NULL);
	pthread_getcpuclockid(idle, &idle_clock);
	usleep(200000);
	failures += check("śpiący wątek prawie nie zużywa CPU", clock_ns(idle_clock) < SPIN_NS / 10);
	pthread_join(idle, NULL);

	pthread_t busy;
	clockid_t busy_clock;
	pthread_create(&busy, NULL, spinner, NULL);
	pthread_getcpuclockid(busy, &busy_clock);
	while (!spinner_ready) {
	}
	failures += check("pthread_getcpuclockid innego wątku", clock_ns(busy_clock) > SPIN_NS / 2);
	spinner_stop = 1;
	pthread_join(busy, NULL);

	uint64_t process = clock_ns(CLOCK_PROCESS_CPUTIME_ID);
	failures += check("czas CPU procesu obejmuje wątki", process > SPIN_NS);

	struct rusage ru;
	getrusage(RUSAGE_SELF, &ru);
	uint64_t rusage_ns = (uint64_t)ru.ru_utime.tv_sec * 1000000000ULL + ru.ru_utime.tv_usec * 1000ULL;
	failures += check("getrusage zgadza się z zegarem procesu", rusage_ns > SPIN_NS);

	printf(failures ? "czas CPU: %d błędów\n" : "czas CPU: wszystko działa\n", failures);
	return failures;
}
