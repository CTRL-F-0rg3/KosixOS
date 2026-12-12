#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#define APPS "/usr/share/java"

static int run(char *path, char **args)
{
	execv(path, args);
	perror(path);
	return 127;
}

static int run_with(char *path, char **extra, int nextra, int argc, char **argv)
{
	char *args[argc + nextra + 1];
	args[0] = path;
	for (int i = 0; i < nextra; i++) args[1 + i] = extra[i];
	for (int i = 1; i <= argc; i++) args[nextra + i] = argv[i];
	return run(path, args);
}

int main(int argc, char **argv)
{
	const char *name = strrchr(argv[0], '/');
	name = name ? name + 1 : argv[0];
	char tool[PATH_MAX], jar[PATH_MAX];
	snprintf(tool, sizeof tool, "%s/bin/%s", JDK_HOME, name);
	if (access(tool, X_OK) != 0) {
		snprintf(tool, sizeof tool, "%s/bin/java", JDK_HOME);
		snprintf(jar, sizeof jar, "%s/%s.jar", APPS, name);
		char *app[] = {"-jar", jar};
		return run_with(tool, app, 2, argc, argv);
	}
	if (strcmp(name, "jshell") == 0) {
		char *local[] = {"--execution", "local"};
		return run_with(tool, local, 2, argc, argv);
	}
	return run_with(tool, NULL, 0, argc, argv);
}
