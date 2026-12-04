#ifndef IPC_H
#define IPC_H

#include <stdint.h>
#include <stddef.h>
#include "kerr.h"

#define IPC_MSG_REGS 6
#define IPC_MSG_CAPS 4
#define IPC_MAX_BUF  4096

typedef uint64_t cap_t;

enum ipc_flags {
    IPC_NONBLOCK = 1u << 0,
    IPC_TIMEOUT  = 1u << 1,
    IPC_GRANT    = 1u << 2
};

struct ipc_msg {
    uint64_t label;
    uint64_t regs[IPC_MSG_REGS];
    cap_t    caps[IPC_MSG_CAPS];
    uint32_t ncaps;
    uint32_t flags;
    uint64_t sender;
};

struct ipc_buf {
    uintptr_t ptr;
    size_t    len;
};

kret_t ipc_send(cap_t ep, const struct ipc_msg *msg, uint32_t flags);
kret_t ipc_recv(cap_t ep, struct ipc_msg *out, uint32_t flags);
kret_t ipc_call(cap_t ep, const struct ipc_msg *msg, struct ipc_msg *reply);
kret_t ipc_reply(const struct ipc_msg *msg);
kret_t ipc_reply_recv(cap_t ep, const struct ipc_msg *reply, struct ipc_msg *next);

#endif
