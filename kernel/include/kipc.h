#ifndef KOSIX_KIPC_H
#define KOSIX_KIPC_H

#include <stddef.h>
#include <stdint.h>
#include "ipc.h"

kret_t ep_create(const char *name, size_t len, int owner);
kret_t ep_lookup(const char *name, size_t len);
kret_t ipc_try_recv(cap_t ep, int pid, struct ipc_msg *out);

kret_t ep_destroy(cap_t ep, int pid);
void ep_proc_exit(int pid);

kret_t shm_create(uint64_t size);
kret_t shm_info(uint64_t id, uint64_t *phys, uint64_t *size);
void shm_ref(uint64_t id);
void shm_unref(uint64_t id);

#endif
