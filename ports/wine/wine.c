/* /usr/bin/wine on KosixOS: the Wine loader with the environment it needs. */
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define LOADER "/usr/lib/wine/x86_64-unix/wine"

int main(int argc, char **argv)
{
	(void)argc;
	/* wineserver shares mappings with its clients: files, not memfds */
	setenv("KOSIX_MEMFD", "0", 1);
	argv[0] = LOADER;
	execv(LOADER, argv);
	perror("wine: " LOADER);
	return 1;
}
