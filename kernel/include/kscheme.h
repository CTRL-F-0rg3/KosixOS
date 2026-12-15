#ifndef KOSIX_KSCHEME_H
#define KOSIX_KSCHEME_H

#include <stddef.h>
#include <stdint.h>
#include "kerr.h"
#include "proc.h"

enum scheme_op {
  SOP_OPEN = 1,
  SOP_READ,
  SOP_WRITE,
  SOP_SEEK,
  SOP_CLOSE,
  SOP_FSTAT,
  SOP_UNLINK,
  SOP_MKDIR,
  SOP_FSYNC,
  SOP_RENAME,
  SOP_CALL,
  SOP_TRUNCATE,
};

struct kfile {
  uint16_t refs;
  uint8_t scheme;
  uint64_t handle;
};

struct scheme_packet {
  uint64_t id;
  uint32_t op;
  uint32_t pid;
  uint64_t scheme;
  uint64_t handle;
  uint64_t arg0;
  uint64_t arg1;
  uint64_t len;
  uint32_t uid;
  uint32_t gid;
  uint32_t ngroups;
  uint32_t groups[CRED_GROUPS];
};

kret_t scheme_create(const char *name, size_t len, int owner);
kret_t scheme_list(char *out, size_t cap);
/* Blocks unless `nonblock`; a non-zero `timeout_ns` limits the wait (K_ETIMEDOUT). */
kret_t scheme_recv(proc_t *daemon, uint64_t scheme, struct scheme_packet *pkt, uint8_t *buf, uint64_t cap, bool nonblock,
                   uint64_t timeout_ns);
kret_t scheme_reply(proc_t *daemon, uint64_t id, int64_t result, const uint8_t *data, uint64_t len);
kret_t scheme_resolve(const char *path, size_t len, size_t *rest);
kret_t scheme_request(proc_t *p, int scheme, uint32_t op, uint64_t handle, uint64_t arg0, uint64_t arg1, uint64_t buf, uint64_t len);
void scheme_proc_exit(proc_t *p);
bool scheme_owned_by(uint64_t scheme, int pid);

int kfile_new(int scheme, uint64_t handle);
struct kfile *kfile_get(uint16_t id);
void kfile_ref(uint16_t id);
void kfile_release(uint16_t id);

#endif
