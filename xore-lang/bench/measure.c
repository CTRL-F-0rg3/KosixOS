// Uruchamia program i wypisuje jego szczytowe zużycie pamięci (kB) na stderr jako "maxrss=<kB>".
// Mierzymy z małego procesu w C: przy pomiarze z Pythona do wyniku wliczałaby się pamięć Pythona sprzed exec.
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    pid_t pid = fork();
    if (pid == 0) {
        execvp(argv[1], argv + 1);
        _exit(127);
    }
    int status;
    struct rusage usage;
    wait4(pid, &status, 0, &usage);
    fprintf(stderr, "maxrss=%ld\n", usage.ru_maxrss);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}
