#include <dlfcn.h>
#include <pthread.h>
#include <stdio.h>

const char *greet(void);

static __thread int per_thread = 1;

static void *in_thread(void *arg)
{
	per_thread = 2;
	return arg;
}

int main(void)
{
	printf("biblioteka: %s\n", greet());

	void *plugin = dlopen("libkosix-plugin.so", RTLD_NOW);
	if (!plugin) {
		printf("dlopen: %s\n", dlerror());
		return 1;
	}
	int (*multiply)(int) = (int (*)(int))dlsym(plugin, "plugin_multiply");
	if (!multiply) {
		printf("dlsym: %s\n", dlerror());
		return 1;
	}
	printf("wtyczka: 6 * 7 = %d\n", multiply(6));
	dlclose(plugin);

	pthread_t thread;
	pthread_create(&thread, NULL, in_thread, NULL);
	pthread_join(thread, NULL);
	printf("TLS po wątku: %d (oczekiwane 1)\n", per_thread);
	printf("linkowanie dynamiczne: %s\n", per_thread == 1 ? "działa" : "BŁĄD");
	return 0;
}
