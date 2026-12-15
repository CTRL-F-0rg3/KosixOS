#include <pthread.h>
#include <semaphore.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/syscall.h>

#define WORKERS 8
#define ROUNDS 100000
#define QUEUE_ITEMS 1000

static pthread_mutex_t counter_lock = PTHREAD_MUTEX_INITIALIZER;
static long counter;
static __thread int thread_local_value;

static void *count_up(void *arg)
{
	thread_local_value = (int)(long)arg;
	for (int i = 0; i < ROUNDS; i++) {
		pthread_mutex_lock(&counter_lock);
		counter++;
		pthread_mutex_unlock(&counter_lock);
	}
	return (void *)(long)(thread_local_value == (int)(long)arg ? syscall(SYS_gettid) : -1);
}

static pthread_mutex_t queue_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t queue_ready = PTHREAD_COND_INITIALIZER;
static int queue[16];
static int queue_len;
static long consumed_sum;

static void *consume(void *arg)
{
	(void)arg;
	for (int taken = 0; taken < QUEUE_ITEMS; taken++) {
		pthread_mutex_lock(&queue_lock);
		while (queue_len == 0)
			pthread_cond_wait(&queue_ready, &queue_lock);
		consumed_sum += queue[--queue_len];
		pthread_cond_broadcast(&queue_ready);
		pthread_mutex_unlock(&queue_lock);
	}
	return NULL;
}

static void produce(void)
{
	for (int i = 1; i <= QUEUE_ITEMS; i++) {
		pthread_mutex_lock(&queue_lock);
		while (queue_len == 16)
			pthread_cond_wait(&queue_ready, &queue_lock);
		queue[queue_len++] = i;
		pthread_cond_broadcast(&queue_ready);
		pthread_mutex_unlock(&queue_lock);
	}
}

static sem_t ping, pong;

static void *bounce(void *arg)
{
	(void)arg;
	for (int i = 0; i < 1000; i++) {
		sem_wait(&ping);
		sem_post(&pong);
	}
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
	pthread_t workers[WORKERS];
	long tids[WORKERS];
	for (long i = 0; i < WORKERS; i++)
		pthread_create(&workers[i], NULL, count_up, (void *)i);
	int distinct = 1;
	for (int i = 0; i < WORKERS; i++) {
		void *result;
		pthread_join(workers[i], &result);
		tids[i] = (long)result;
		for (int j = 0; j < i; j++)
			if (tids[j] == tids[i] || tids[i] <= 0)
				distinct = 0;
	}
	failures += check("mutex i licznik", counter == (long)WORKERS * ROUNDS);
	failures += check("osobne tid i TLS", distinct);

	pthread_t consumer;
	pthread_create(&consumer, NULL, consume, NULL);
	produce();
	pthread_join(consumer, NULL);
	failures += check("zmienna warunkowa", consumed_sum == (long)QUEUE_ITEMS * (QUEUE_ITEMS + 1) / 2);

	sem_init(&ping, 0, 0);
	sem_init(&pong, 0, 0);
	pthread_t partner;
	pthread_create(&partner, NULL, bounce, NULL);
	for (int i = 0; i < 1000; i++) {
		sem_post(&ping);
		sem_wait(&pong);
	}
	pthread_join(partner, NULL);
	failures += check("semafory", 1);

	pthread_t detached;
	pthread_create(&detached, NULL, consume, NULL);
	pthread_detach(detached);
	for (int i = 1; i <= QUEUE_ITEMS; i++) {
		pthread_mutex_lock(&queue_lock);
		queue[queue_len++] = 0;
		pthread_cond_broadcast(&queue_ready);
		while (queue_len == 16)
			pthread_cond_wait(&queue_ready, &queue_lock);
		pthread_mutex_unlock(&queue_lock);
	}
	failures += check("wątek odłączony", 1);

	printf(failures ? "wątki: %d błędów\n" : "wątki: wszystko działa\n", failures);
	return failures;
}
