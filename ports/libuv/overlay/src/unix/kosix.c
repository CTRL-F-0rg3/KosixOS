#include "uv.h"
#include "internal.h"

#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/sysinfo.h>

extern char** environ;
extern char* program_invocation_name;

int uv_exepath(char* buffer, size_t* size) {
  if (buffer == NULL || size == NULL || *size == 0)
    return UV_EINVAL;
  return uv__search_path(program_invocation_name, buffer, size);
}

int uv_resident_set_memory(size_t* rss) {
  *rss = 0;
  return 0;
}

static int system_info(struct sysinfo* info) {
  return sysinfo(info) == 0 ? 0 : UV__ERR(errno);
}

uint64_t uv_get_free_memory(void) {
  struct sysinfo info;
  if (system_info(&info) != 0)
    return 0;
  return (uint64_t) info.freeram * info.mem_unit;
}

uint64_t uv_get_total_memory(void) {
  struct sysinfo info;
  if (system_info(&info) != 0)
    return 0;
  return (uint64_t) info.totalram * info.mem_unit;
}

uint64_t uv_get_constrained_memory(void) {
  return 0;
}

uint64_t uv_get_available_memory(void) {
  return uv_get_free_memory();
}

int uv_uptime(double* uptime) {
  struct sysinfo info;
  int err = system_info(&info);
  if (err != 0)
    return err;
  *uptime = info.uptime;
  return 0;
}

void uv_loadavg(double avg[3]) {
  avg[0] = avg[1] = avg[2] = 0;
}

int uv_cpu_info(uv_cpu_info_t** cpu_infos, int* count) {
  long cpus = sysconf(_SC_NPROCESSORS_ONLN);
  if (cpus < 1)
    cpus = 1;
  uv_cpu_info_t* info = uv__calloc(cpus, sizeof(*info));
  if (info == NULL)
    return UV_ENOMEM;
  for (long i = 0; i < cpus; i++) {
    info[i].model = uv__strdup("x86_64");
    if (info[i].model == NULL) {
      uv_free_cpu_info(info, (int) i);
      return UV_ENOMEM;
    }
  }
  *cpu_infos = info;
  *count = (int) cpus;
  return 0;
}

static int connect_stdio(posix_spawn_file_actions_t* actions, int fd, int source) {
  if (source >= 0)
    return posix_spawn_file_actions_adddup2(actions, source, fd);
  int mode = fd == 0 ? O_RDONLY : O_RDWR;
  return posix_spawn_file_actions_addopen(actions, fd, "/dev/null", mode, 0);
}

int uv__kosix_spawn(const uv_process_options_t* options,
                    int stdio_count,
                    int (*pipes)[2],
                    pid_t* pid) {
  posix_spawn_file_actions_t actions;
  int err = posix_spawn_file_actions_init(&actions);
  if (err != 0)
    return UV__ERR(err);

  for (int fd = 0; fd < 3 && err == 0; fd++)
    err = connect_stdio(&actions, fd, fd < stdio_count ? pipes[fd][1] : -1);
  if (err == 0 && options->cwd != NULL)
    err = posix_spawn_file_actions_addchdir_np(&actions, options->cwd);

  char** env = options->env != NULL ? options->env : environ;
  if (err == 0)
    err = posix_spawnp(pid, options->file, &actions, NULL, options->args, env);

  posix_spawn_file_actions_destroy(&actions);
  return err == 0 ? 0 : UV__ERR(err);
}

int uv_interface_addresses(uv_interface_address_t** addresses, int* count) {
  *addresses = NULL;
  *count = 0;
  return 0;
}

void uv_free_interface_addresses(uv_interface_address_t* addresses, int count) {
  (void) count;
  uv__free(addresses);
}
