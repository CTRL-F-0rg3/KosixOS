#include "kscheme.h"
#include "kstring.h"
#include "ksys.h"
#include "mm/vmm.h"
#include <stdbool.h>

#define SCHEME_MAX 32
#define SCHEME_NAME 16
#define REQ_MAX 256
#define KFILE_MAX 4096

struct scheme {
  bool used;
  char name[SCHEME_NAME];
  size_t name_len;
  int owner;
  uint32_t owner_uid;
};

struct request {
  bool used;
  bool taken;
  uint64_t id;
  int pid;
  int scheme;
  uint32_t op;
  uint64_t handle;
  uint64_t arg0;
  uint64_t arg1;
  uint64_t buf;
  uint64_t len;
};

static struct scheme g_schemes[SCHEME_MAX];
static struct request g_reqs[REQ_MAX];
static uint64_t g_next_id = 1;
static struct kfile g_files[KFILE_MAX];

static bool name_char(char c) {
  return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.';
}

kret_t scheme_create(const char *name, size_t len, int owner) {
  proc_t *creator = proc_alive(owner);
  uint32_t uid = creator != NULL ? creator->cred.uid : 0;
  if (len == 0 || len > SCHEME_NAME) return K_EINVAL;
  for (size_t i = 0; i < len; i++) {
    if (!name_char(name[i])) return K_EINVAL;
  }
  int free_slot = -1;
  for (int i = 0; i < SCHEME_MAX; i++) {
    struct scheme *s = &g_schemes[i];
    if (!s->used) {
      if (free_slot < 0) free_slot = i;
      continue;
    }
    if (s->name_len == len && memcmp(s->name, name, len) == 0) {
      if (proc_alive(s->owner) != NULL) return K_EEXIST;
      if (s->owner_uid == 0 && uid != 0) return K_EPERM;
      free_slot = i;
      break;
    }
  }
  if (free_slot < 0) return K_ENOMEM;
  struct scheme *s = &g_schemes[free_slot];
  memset(s, 0, sizeof(*s));
  memcpy(s->name, name, len);
  s->name_len = len;
  s->owner = owner;
  s->owner_uid = uid;
  s->used = true;
  return free_slot + 1;
}

kret_t scheme_list(char *out, size_t cap) {
  size_t n = 0;
  for (int i = 0; i < SCHEME_MAX; i++) {
    struct scheme *s = &g_schemes[i];
    if (!s->used || proc_alive(s->owner) == NULL) continue;
    if (n + s->name_len + 1 > cap) break;
    memcpy(out + n, s->name, s->name_len);
    n += s->name_len;
    out[n++] = '\n';
  }
  return (kret_t)n;
}

kret_t scheme_resolve(const char *path, size_t len, size_t *rest) {
  size_t colon = len;
  for (size_t i = 0; i < len; i++) {
    if (path[i] == ':') {
      colon = i;
      break;
    }
    if (!name_char(path[i])) break;
  }
  const char *name = "file";
  size_t name_len = 4;
  *rest = 0;
  if (colon < len) {
    name = path;
    name_len = colon;
    *rest = colon + 1;
  }
  for (int i = 0; i < SCHEME_MAX; i++) {
    struct scheme *s = &g_schemes[i];
    if (s->used && s->name_len == name_len && memcmp(s->name, name, name_len) == 0) {
      return proc_alive(s->owner) != NULL ? i : K_EDEAD;
    }
  }
  return K_EBADCAP;
}

static void complete(struct request *r, int64_t result) {
  proc_t *c = r->pid > 0 ? proc_alive(r->pid) : NULL;
  if (c != NULL && c->sreq == (uint32_t)(r - g_reqs) + 1 && !c->sdone) {
    c->sresult = result;
    c->sdone = true;
    proc_wake_waiting(W_SCHEME_REPLY, (uint64_t)c->pid);
  }
  r->used = false;
}

static struct request *enqueue(int pid, int scheme, uint32_t op, uint64_t handle, uint64_t arg0, uint64_t arg1, uint64_t buf, uint64_t len) {
  for (int i = 0; i < REQ_MAX; i++) {
    struct request *r = &g_reqs[i];
    if (r->used) continue;
    *r = (struct request){
        .used = true,
        .id = g_next_id++,
        .pid = pid,
        .scheme = scheme,
        .op = op,
        .handle = handle,
        .arg0 = arg0,
        .arg1 = arg1,
        .buf = buf,
        .len = len,
    };
    proc_wake_waiting(W_SCHEME_RECV, (uint64_t)g_schemes[scheme].owner);
    proc_t *owner = proc_alive(g_schemes[scheme].owner);
    if (owner != NULL) proc_poke(owner);
    return r;
  }
  return NULL;
}

kret_t scheme_request(proc_t *p, int scheme, uint32_t op, uint64_t handle, uint64_t arg0, uint64_t arg1, uint64_t buf, uint64_t len) {
  if (p->sreq != 0 && p->sdone) {
    int64_t r = p->sresult;
    p->sreq = 0;
    p->sdone = false;
    return r;
  }
  if (p->sreq == 0) {
    if (scheme < 0 || scheme >= SCHEME_MAX || !g_schemes[scheme].used) return K_EBADCAP;
    if (proc_alive(g_schemes[scheme].owner) == NULL) return K_EDEAD;
    struct request *r = enqueue(p->pid, scheme, op, handle, arg0, arg1, buf, len);
    if (r == NULL) return K_EAGAIN;
    p->sreq = (uint32_t)(r - g_reqs) + 1;
    p->sdone = false;
  }
  proc_block(p, W_SCHEME_REPLY, (uint64_t)p->pid, 0);
  return K_RETRY;
}

static bool has_input(uint32_t op) {
  return op == SOP_OPEN || op == SOP_WRITE || op == SOP_UNLINK || op == SOP_MKDIR || op == SOP_RENAME || op == SOP_CALL;
}

kret_t scheme_recv(proc_t *daemon, uint64_t scheme, struct scheme_packet *pkt, uint8_t *buf, uint64_t cap, bool nonblock,
                   uint64_t timeout_ns) {
  for (;;) {
    struct request *best = NULL;
    for (int i = 0; i < REQ_MAX; i++) {
      struct request *r = &g_reqs[i];
      if (!r->used || r->taken || g_schemes[r->scheme].owner != daemon->group->pid) continue;
      if (scheme != 0 && (uint64_t)r->scheme + 1 != scheme) continue;
      if (best == NULL || r->id < best->id) best = r;
    }
    if (best == NULL) {
      if (nonblock) return K_EAGAIN;
      if (timeout_ns != 0 && daemon->deadline == 0) {
        daemon->deadline = time_ticks() + timeout_ns / (1000000000ULL / PROC_TICK_HZ) + 1;
      } else if (timeout_ns != 0 && time_ticks() >= daemon->deadline) {
        return K_ETIMEDOUT;
      }
      if (timeout_ns != 0 && daemon->group->irq_kick) {
        daemon->group->irq_kick = false;
        return K_ETIMEDOUT;
      }
      proc_block(daemon, W_SCHEME_RECV, (uint64_t)daemon->group->pid, daemon->deadline);
      return K_RETRY;
    }
    proc_t *client = best->pid > 0 ? proc_alive(best->pid) : NULL;
    if (best->pid > 0 && client == NULL) {
      best->used = false;
      continue;
    }
    uint64_t n = best->len;
    if (has_input(best->op)) {
      if (n > cap) n = cap;
      if (n > 0 && !vmm_copy(client->space, best->buf, buf, n, false)) {
        complete(best, K_EFAULT);
        continue;
      }
    }
    best->taken = true;
    *pkt = (struct scheme_packet){
        .id = best->id,
        .op = best->op,
        .pid = (uint32_t)(best->pid > 0 ? best->pid : 0),
        .scheme = (uint64_t)best->scheme + 1,
        .handle = best->handle,
        .arg0 = best->arg0,
        .arg1 = best->arg1,
        .len = n,
    };
    if (client != NULL) {
      const struct cred *c = &client->group->cred;
      pkt->uid = c->uid;
      pkt->gid = c->gid;
      pkt->ngroups = c->ngroups;
      memcpy(pkt->groups, c->groups, sizeof(pkt->groups));
    }
    if (best->pid == 0) best->used = false;
    return K_OK;
  }
}

kret_t scheme_reply(proc_t *daemon, uint64_t id, int64_t result, const uint8_t *data, uint64_t len) {
  for (int i = 0; i < REQ_MAX; i++) {
    struct request *r = &g_reqs[i];
    if (!r->used || !r->taken || r->id != id) continue;
    if (g_schemes[r->scheme].owner != daemon->group->pid) return K_EPERM;
    proc_t *client = r->pid > 0 ? proc_alive(r->pid) : NULL;
    if (r->pid > 0 && client == NULL) {
      complete(r, K_EDEAD);
      return K_EDEAD;
    }
    if (r->op == SOP_READ || r->op == SOP_FSTAT || r->op == SOP_CALL) {
      if (result >= 0) {
        uint64_t n = len < r->len ? len : r->len;
        if (client != NULL && n > 0 && !vmm_copy(client->space, r->buf, (uint8_t *)data, n, true)) result = K_EFAULT;
        else if (r->op == SOP_READ) result = (int64_t)n;
      }
    }
    complete(r, result);
    return K_OK;
  }
  return K_EINVAL;
}

bool scheme_owned_by(uint64_t scheme, int pid) {
  return scheme >= 1 && scheme <= SCHEME_MAX && g_schemes[scheme - 1].used && g_schemes[scheme - 1].owner == pid;
}

int kfile_new(int scheme, uint64_t handle) {
  for (int i = 0; i < KFILE_MAX; i++) {
    if (g_files[i].refs != 0) continue;
    g_files[i] = (struct kfile){.refs = 1, .scheme = (uint8_t)scheme, .handle = handle};
    return i + 1;
  }
  return -1;
}

struct kfile *kfile_get(uint16_t id) {
  if (id == 0 || id > KFILE_MAX || g_files[id - 1].refs == 0) return NULL;
  return &g_files[id - 1];
}

void kfile_ref(uint16_t id) {
  struct kfile *f = kfile_get(id);
  if (f != NULL) f->refs++;
}

void kfile_release(uint16_t id) {
  struct kfile *f = kfile_get(id);
  if (f == NULL || --f->refs != 0) return;
  if (g_schemes[f->scheme].used && proc_alive(g_schemes[f->scheme].owner) != NULL) {
    enqueue(0, f->scheme, SOP_CLOSE, f->handle, 0, 0, 0, 0);
  }
}

void scheme_proc_exit(proc_t *p) {
  for (int i = 0; i < PROC_FD_MAX; i++) {
    struct proc_fd *fd = &p->fds[i];
    if (!fd->used) continue;
    fd->used = false;
    kfile_release(fd->file);
  }
  for (int i = 0; i < REQ_MAX; i++) {
    struct request *r = &g_reqs[i];
    if (r->used && g_schemes[r->scheme].owner == p->pid) complete(r, K_EDEAD);
  }
  for (int i = 0; i < SCHEME_MAX; i++) {
    if (g_schemes[i].used && g_schemes[i].owner == p->pid) g_schemes[i].used = false;
  }
  p->sreq = 0;
  p->sdone = false;
}
