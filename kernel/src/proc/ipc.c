#include "kipc.h"
#include "kstring.h"
#include "proc.h"
#include <stdbool.h>

#define EP_MAX 32
#define EP_QUEUE 64
#define EP_NAME 16

struct endpoint {
  bool used;
  char name[EP_NAME];
  size_t name_len;
  int owner;
  struct ipc_msg queue[EP_QUEUE];
  unsigned head;
  unsigned count;
};

static struct endpoint g_eps[EP_MAX];

static struct endpoint *ep_get(cap_t ep) {
  if (ep == 0 || ep > EP_MAX || !g_eps[ep - 1].used) return NULL;
  return &g_eps[ep - 1];
}

kret_t ep_lookup(const char *name, size_t len) {
  for (int i = 0; i < EP_MAX; i++) {
    if (g_eps[i].used && g_eps[i].name_len == len && memcmp(g_eps[i].name, name, len) == 0) return i + 1;
  }
  return K_EAGAIN;
}

kret_t ep_create(const char *name, size_t len, int owner) {
  if (len == 0 || len > EP_NAME) return K_EINVAL;
  if (ep_lookup(name, len) > 0) return K_EEXIST;
  for (int i = 0; i < EP_MAX; i++) {
    if (!g_eps[i].used) {
      memset(&g_eps[i], 0, sizeof(g_eps[i]));
      memcpy(g_eps[i].name, name, len);
      g_eps[i].name_len = len;
      g_eps[i].owner = owner;
      g_eps[i].used = true;
      return i + 1;
    }
  }
  return K_ENOMEM;
}

kret_t ep_destroy(cap_t ep, int pid) {
  struct endpoint *e = ep_get(ep);
  if (e == NULL) return K_EBADCAP;
  if (e->owner != pid) return K_EPERM;
  e->used = false;
  proc_wake_waiting(W_IPC_RECV, ep);
  return K_OK;
}

void ep_proc_exit(int pid) {
  for (int i = 0; i < EP_MAX; i++) {
    if (g_eps[i].used && g_eps[i].owner == pid) g_eps[i].used = false;
  }
}

kret_t ipc_send(cap_t ep, const struct ipc_msg *msg, uint32_t flags) {
  (void)flags;
  struct endpoint *e = ep_get(ep);
  if (e == NULL) return K_EBADCAP;
  proc_t *owner = proc_by_pid(e->owner);
  if (owner == NULL) return K_EDEAD;
  if (e->count == EP_QUEUE) return K_EAGAIN;
  struct ipc_msg *slot = &e->queue[(e->head + e->count) % EP_QUEUE];
  *slot = *msg;
  slot->sender = (uint64_t)proc_current()->pid;
  slot->ncaps = 0;
  e->count++;
  proc_wake_waiting(W_IPC_RECV, ep);
  proc_poke(owner);
  return K_OK;
}

kret_t ipc_try_recv(cap_t ep, int pid, struct ipc_msg *out) {
  struct endpoint *e = ep_get(ep);
  if (e == NULL) return K_EBADCAP;
  if (e->owner != pid) return K_EPERM;
  if (e->count == 0) return K_EAGAIN;
  *out = e->queue[e->head];
  e->head = (e->head + 1) % EP_QUEUE;
  e->count--;
  return K_OK;
}

kret_t ipc_reply(const struct ipc_msg *msg) {
  proc_t *target = proc_by_pid((int)msg->sender);
  if (target == NULL || !target->call_pending) return K_EDEAD;
  target->reply = *msg;
  target->reply.sender = (uint64_t)proc_current()->pid;
  target->reply_ready = true;
  proc_wake_waiting(W_IPC_REPLY, (uint64_t)target->pid);
  return K_OK;
}
