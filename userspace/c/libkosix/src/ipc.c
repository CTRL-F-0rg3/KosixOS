#include <string.h>

#include "kosix/ipc.h"
#include "kosix/sys.h"

#define RECV_NONBLOCK 1
#define RECV_TIMEOUT 2

kx_endpoint kx_endpoint_create(const char *name)
{
	long r = kx_syscall(KX_SYS_EP_CREATE, (long)name, (long)strlen(name), 0, 0);
	return r > 0 ? r : 0;
}

kx_endpoint kx_endpoint_lookup(const char *name)
{
	long r = kx_syscall(KX_SYS_EP_LOOKUP, (long)name, (long)strlen(name), 0, 0);
	return r > 0 ? r : 0;
}

kx_endpoint kx_endpoint_wait(const char *name)
{
	kx_endpoint ep;
	while ((ep = kx_endpoint_lookup(name)) == 0)
		kx_sleep_ms(5);
	return ep;
}

void kx_endpoint_destroy(kx_endpoint ep)
{
	kx_syscall(KX_SYS_EP_DESTROY, ep, 0, 0, 0);
}

bool kx_send(kx_endpoint ep, const struct kx_msg *msg)
{
	return kx_syscall(KX_SYS_IPC_SEND, ep, (long)msg, 0, 0) == 0;
}

bool kx_call(kx_endpoint ep, const struct kx_msg *msg, struct kx_msg *reply)
{
	memset(reply, 0, sizeof *reply);
	return kx_syscall(KX_SYS_IPC_CALL, ep, (long)msg, (long)reply, 0) == 0;
}

bool kx_recv(kx_endpoint ep, struct kx_msg *msg, uint64_t timeout_ms)
{
	memset(msg, 0, sizeof *msg);
	return kx_syscall(KX_SYS_IPC_RECV, ep, (long)msg, RECV_TIMEOUT, (long)(timeout_ms * 1000000u)) == 0;
}

bool kx_try_recv(kx_endpoint ep, struct kx_msg *msg)
{
	memset(msg, 0, sizeof *msg);
	return kx_syscall(KX_SYS_IPC_RECV, ep, (long)msg, RECV_NONBLOCK, 0) == 0;
}

bool kx_reply(const struct kx_msg *reply)
{
	return kx_syscall(KX_SYS_IPC_REPLY, (long)reply, 0, 0, 0) == 0;
}

bool kx_shm_map(struct kx_shm *shm, uint64_t id, size_t len)
{
	long addr = kx_syscall(KX_SYS_SHM_MAP, (long)id, 0, 0, 0);
	if (addr <= 0)
		return false;
	shm->id = id;
	shm->addr = (void *)addr;
	shm->len = len;
	return true;
}

bool kx_shm_create(struct kx_shm *shm, size_t len)
{
	long id = kx_syscall(KX_SYS_SHM_CREATE, (long)len, 0, 0, 0);
	return id > 0 && kx_shm_map(shm, (uint64_t)id, len);
}

void kx_shm_unmap(struct kx_shm *shm)
{
	if (shm->addr != NULL)
		kx_syscall(KX_SYS_SHM_UNMAP, (long)shm->id, (long)shm->addr, 0, 0);
	shm->addr = NULL;
}
