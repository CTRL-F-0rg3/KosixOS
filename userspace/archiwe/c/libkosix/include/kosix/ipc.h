#ifndef KOSIX_IPC_H
#define KOSIX_IPC_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define KX_MSG_REGS 6

struct kx_msg {
	uint64_t label;
	uint64_t regs[KX_MSG_REGS];
	uint64_t caps[4];
	uint32_t ncaps;
	uint32_t flags;
	uint64_t sender;
};

typedef long kx_endpoint;

struct kx_shm {
	uint64_t id;
	void *addr;
	size_t len;
};

kx_endpoint kx_endpoint_create(const char *name);
kx_endpoint kx_endpoint_lookup(const char *name);
kx_endpoint kx_endpoint_wait(const char *name);
void kx_endpoint_destroy(kx_endpoint ep);

bool kx_send(kx_endpoint ep, const struct kx_msg *msg);
bool kx_call(kx_endpoint ep, const struct kx_msg *msg, struct kx_msg *reply);
bool kx_recv(kx_endpoint ep, struct kx_msg *msg, uint64_t timeout_ms);
bool kx_try_recv(kx_endpoint ep, struct kx_msg *msg);
bool kx_reply(const struct kx_msg *reply);

bool kx_shm_create(struct kx_shm *shm, size_t len);
bool kx_shm_map(struct kx_shm *shm, uint64_t id, size_t len);
void kx_shm_unmap(struct kx_shm *shm);

#ifdef __cplusplus
}
#endif

#endif
