#include "ksys.h"
#include "console.h"
#include "dev/blk.h"
#include "dev/fb.h"
#include "dev/input.h"
#include "dev/devio.h"
#include "dev/pci.h"
#include "dev/acpi.h"
#include "kipc.h"
#include "kscheme.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "proc.h"

#define ARGS uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3, uint64_t a4, uint64_t a5
#define UNUSED_ARGS (void)a0; (void)a1; (void)a2; (void)a3; (void)a4; (void)a5
#define BLK_BOUNCE_SECTORS 128
#define NS_PER_TICK (1000000000ULL / PROC_TICK_HZ)
#define SPAWN_IMAGE_MAX (64ULL << 20)

struct sysinfo {
  uint64_t mem_total;
  uint64_t mem_free;
  uint64_t uptime_ns;
  uint64_t procs;
};

struct blk_info {
  uint64_t sectors;
  uint64_t sector_size;
  char model[48];
};

static uint64_t g_boot_unix;
static uint64_t g_bounce;

void sys_init(uint64_t boot_unix_time) {
  g_boot_unix = boot_unix_time;
  g_bounce = pmm_alloc_pages_zeroed(BLK_BOUNCE_SECTORS * 512 / 4096);
}

static bool user_ok(uint64_t ptr, uint64_t len) {
  return ptr != 0 && ptr < USER_SPACE_END && len <= USER_SPACE_END - ptr;
}

static bool has_cap(uint32_t cap) { return (proc_current()->caps & cap) != 0; }

static uint64_t to_ticks(uint64_t ns) {
  uint64_t t = (ns + NS_PER_TICK - 1) / NS_PER_TICK;
  return t == 0 ? 1 : t;
}

static kret_t block_until(enum proc_wait wait, uint64_t obj, uint64_t timeout_ns) {
  proc_t *p = proc_current();
  if (p->deadline == 0) {
    p->deadline = timeout_ns == UINT64_MAX ? UINT64_MAX : time_ticks() + to_ticks(timeout_ns);
  } else if (time_ticks() >= p->deadline) {
    return K_ETIMEDOUT;
  }
  proc_block(p, wait, obj, p->deadline == UINT64_MAX ? 0 : p->deadline);
  return K_RETRY;
}

static uint64_t map_phys(uint64_t phys, uint64_t size, uint64_t flags) {
  proc_t *p = proc_current();
  uint64_t va = p->mmap_next;
  size = (size + 4095) & ~4095ULL;
  if (!vmm_map_in(p->space, va, phys, size, flags | VMM_READ | VMM_USER)) return 0;
  p->mmap_next += size + 4096;
  return va;
}

kret_t sys_exit(ARGS) {
  UNUSED_ARGS;
  proc_kill_current((int)a0);
  return K_OK;
}

kret_t sys_yield(ARGS) {
  UNUSED_ARGS;
  proc_request_resched();
  return K_OK;
}

kret_t sys_debug_write(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, a1) || a1 > 4096) return K_EFAULT;
  console_write((const char *)a0, a1);
  return (kret_t)a1;
}

kret_t sys_getpid(ARGS) {
  UNUSED_ARGS;
  return proc_current()->pid;
}

kret_t sys_sleep_ns(ARGS) {
  UNUSED_ARGS;
  kret_t r = block_until(W_SLEEP, 0, a0);
  return r == K_ETIMEDOUT ? K_OK : r;
}

kret_t sys_time_ns(ARGS) {
  UNUSED_ARGS;
  return (kret_t)time_ns();
}

kret_t sys_clock_realtime(ARGS) {
  UNUSED_ARGS;
  return (kret_t)(g_boot_unix * 1000000000ULL + time_ns());
}

kret_t sys_vm_map(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  uint64_t size = (a1 + 4095) & ~4095ULL;
  if (size == 0 || size > (1ULL << 32)) return K_EINVAL;
  uint64_t va = p->mmap_next;
  uint64_t flags = VMM_READ | VMM_USER | VMM_OWNED | ((a2 & 2) ? VMM_WRITE : 0);
  for (uint64_t off = 0; off < size; off += 4096) {
    uint64_t pa = pmm_alloc_pages_zeroed(1);
    if (pa == 0 || !vmm_map_in(p->space, va + off, pa, 4096, flags)) {
      if (pa) pmm_free_page(pa);
      vmm_unmap_in(p->space, va, off);
      return K_ENOMEM;
    }
  }
  p->mmap_next += size + 4096;
  return (kret_t)va;
}

kret_t sys_vm_unmap(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, a1) || (a0 & 4095)) return K_EINVAL;
  vmm_unmap_in(proc_current()->space, a0, (a1 + 4095) & ~4095ULL);
  return K_OK;
}

kret_t sys_ep_create(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, a1)) return K_EFAULT;
  return ep_create((const char *)a0, a1, proc_current()->pid);
}

kret_t sys_ep_lookup(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, a1)) return K_EFAULT;
  return ep_lookup((const char *)a0, a1);
}

kret_t sys_ipc_send(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct ipc_msg))) return K_EFAULT;
  return ipc_send(a0, (const struct ipc_msg *)a1, (uint32_t)a2);
}

kret_t sys_ipc_recv(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct ipc_msg))) return K_EFAULT;
  proc_t *p = proc_current();
  kret_t r = ipc_try_recv(a0, p->pid, (struct ipc_msg *)a1);
  if (r != K_EAGAIN || (a2 & IPC_NONBLOCK)) return r;
  if (p->poked) {
    p->poked = false;
    return K_EAGAIN;
  }
  return block_until(W_IPC_RECV, a0, (a2 & IPC_TIMEOUT) ? a3 : UINT64_MAX);
}

kret_t sys_ipc_call(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct ipc_msg)) || !user_ok(a2, sizeof(struct ipc_msg))) return K_EFAULT;
  proc_t *p = proc_current();
  if (!p->call_pending) {
    p->reply_ready = false;
    kret_t r = ipc_send(a0, (const struct ipc_msg *)a1, 0);
    if (r != K_OK) return r;
    p->call_pending = true;
  }
  if (p->reply_ready) {
    *(struct ipc_msg *)a2 = p->reply;
    p->call_pending = false;
    p->reply_ready = false;
    return K_OK;
  }
  proc_block(p, W_IPC_REPLY, (uint64_t)p->pid, 0);
  return K_RETRY;
}

kret_t sys_ipc_reply(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, sizeof(struct ipc_msg))) return K_EFAULT;
  return ipc_reply((const struct ipc_msg *)a0);
}

kret_t sys_shm_create(ARGS) {
  UNUSED_ARGS;
  return shm_create(a0);
}

kret_t sys_shm_map(ARGS) {
  UNUSED_ARGS;
  uint64_t phys, size;
  kret_t r = shm_info(a0, &phys, &size);
  if (r != K_OK) return r;
  proc_t *p = proc_current();
  struct proc_shm *slot = NULL;
  for (int i = 0; i < PROC_SHM_MAX && slot == NULL; i++) {
    if (p->shm[i].id == 0) slot = &p->shm[i];
  }
  if (slot == NULL) return K_ENOMEM;
  uint64_t va = map_phys(phys, size, VMM_WRITE);
  if (va == 0) return K_ENOMEM;
  slot->id = (uint16_t)a0;
  slot->va = va;
  slot->size = size;
  shm_ref(a0);
  return (kret_t)va;
}

kret_t sys_shm_unmap(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  for (int i = 0; i < PROC_SHM_MAX; i++) {
    struct proc_shm *s = &p->shm[i];
    if (s->id == 0 || s->id != a0 || (a1 != 0 && s->va != a1)) continue;
    vmm_unmap_in(p->space, s->va, (s->size + 4095) & ~4095ULL);
    shm_unref(s->id);
    s->id = 0;
    return K_OK;
  }
  return K_EBADCAP;
}

kret_t sys_ep_destroy(ARGS) {
  UNUSED_ARGS;
  return ep_destroy(a0, proc_current()->pid);
}

kret_t sys_fb_info(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_FB)) return K_EPERM;
  if (!user_ok(a0, sizeof(struct fb_info))) return K_EFAULT;
  if (g_fb_info.phys == 0) return K_ENOSYS;
  *(struct fb_info *)a0 = g_fb_info;
  return K_OK;
}

kret_t sys_fb_map(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_FB)) return K_EPERM;
  if (g_fb_info.phys == 0) return K_ENOSYS;
  uint64_t va = map_phys(g_fb_info.phys, g_fb_info.pitch * g_fb_info.height, VMM_WRITE | VMM_WTHRU);
  return va ? (kret_t)va : K_ENOMEM;
}

kret_t sys_input_read(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_INPUT)) return K_EPERM;
  if (a1 == 0 || !user_ok(a0, a1 * sizeof(struct input_event))) return K_EFAULT;
  proc_t *p = proc_current();
  size_t n = input_pop(p->vt_mask, (struct input_event *)a0, a1);
  if (n > 0 || a2 == 0 || p->poked) {
    p->poked = false;
    return (kret_t)n;
  }
  kret_t r = block_until(W_INPUT, 0, a2);
  return r == K_ETIMEDOUT ? 0 : r;
}

kret_t sys_vt(ARGS) {
  UNUSED_ARGS;
  switch (a0) {
  case VT_GET:
    return (kret_t)vt_active();
  case VT_SWITCH:
    if (!has_cap(CAP_INPUT)) return K_EPERM;
    return vt_switch((unsigned)a1) == 0 ? K_OK : K_EINVAL;
  case VT_BIND: {
    if (!has_cap(CAP_INPUT)) return K_EPERM;
    uint32_t mask = (uint32_t)a1 & ((1u << VT_COUNT) - 1) & ~((1u << VT_FIRST) - 1);
    if (mask == 0) return K_EINVAL;
    proc_current()->vt_mask = mask;
    return K_OK;
  }
  default:
    return K_EINVAL;
  }
}

kret_t sys_pci_list(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a1 > DEV_MAX || !user_ok(a0, a1 * sizeof(struct dev_info))) return K_EFAULT;
  return (kret_t)devio_list((struct dev_info *)a0, a1);
}

kret_t sys_pci_cfg(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  const struct dev_info *d = devio_find((uint32_t)a0);
  if (d == NULL || a1 > 252 || (a1 & 3)) return K_EINVAL;
  if (a3 != 0) {
    pci_write32(d->bus, d->slot, d->func, (uint8_t)a1, (uint32_t)a2);
    return K_OK;
  }
  return (kret_t)pci_read32(d->bus, d->slot, d->func, (uint8_t)a1);
}

kret_t sys_dev_map(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  const struct dev_info *d = devio_find((uint32_t)a0);
  if (d == NULL || a1 >= DEV_BARS || (d->bar_io & (1U << a1)) || d->bar[a1] == 0 || d->bar_size[a1] == 0) return K_EINVAL;
  uint64_t va = map_phys(d->bar[a1], d->bar_size[a1], VMM_WRITE | VMM_NOCACHE);
  return va ? (kret_t)va : K_ENOMEM;
}

kret_t sys_pio(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  int64_t r = devio_pio((unsigned)a0, (uint32_t)a1, (uint32_t)a2);
  return r < 0 ? K_EPERM : (kret_t)r;
}

kret_t sys_irq(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  proc_t *p = proc_current();
  switch (a0) {
  case IRQ_CLAIM:
    return irq_claim((unsigned)a1, p->pid) == 0 ? K_OK : K_EINVAL;
  case IRQ_RELEASE:
    return irq_release((unsigned)a1, p->pid) == 0 ? K_OK : K_EINVAL;
  case IRQ_WAIT: {
    uint32_t fired = irq_take(p->pid, (uint32_t)a1);
    if (fired != 0 || a2 == 0) return (kret_t)fired;
    kret_t r = block_until(W_IRQ, (uint64_t)p->pid, a2);
    if (r != K_OK && r != K_ETIMEDOUT) return r;
    return (kret_t)irq_take(p->pid, (uint32_t)a1);
  }
  default:
    return K_EINVAL;
  }
}

kret_t sys_input_push(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a0 < INPUT_KEY || a0 > INPUT_BTN) return K_EINVAL;
  input_push((uint8_t)a0, (uint16_t)a1, (int32_t)a2);
  return K_OK;
}

kret_t sys_blk_info(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  if (!user_ok(a1, sizeof(struct blk_info))) return K_EFAULT;
  struct blk_info *out = (struct blk_info *)a1;
  memset(out, 0, sizeof(*out));
  out->sector_size = 512;
  return ahci_disk_info((uint32_t)a0, &out->sectors, out->model) == 0 ? K_OK : K_EINVAL;
}

kret_t sys_blk_read(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  if (a2 == 0 || a2 > BLK_BOUNCE_SECTORS || !user_ok(a3, a2 * 512)) return K_EINVAL;
  if (g_bounce == 0) return K_ENOMEM;
  if (ahci_read((uint32_t)a0, a1, (uint32_t)a2, g_bounce) != 0) return K_EFAULT;
  memcpy((void *)a3, phys_to_virt(g_bounce), a2 * 512);
  return (kret_t)a2;
}

kret_t sys_sysinfo(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, sizeof(struct sysinfo))) return K_EFAULT;
  struct sysinfo *out = (struct sysinfo *)a0;
  out->mem_total = pmm_total_bytes();
  out->mem_free = pmm_free_bytes();
  out->uptime_ns = time_ns();
  out->procs = 0;
  for (int pid = 1; pid < 64; pid++) {
    if (proc_by_pid(pid)) out->procs++;
  }
  return K_OK;
}

struct proc_info {
  uint64_t pid;
  uint64_t state;
  uint64_t caps;
  char name[16];
};

kret_t sys_proc_info(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct proc_info))) return K_EFAULT;
  for (int i = (int)a0; i < PROC_MAX; i++) {
    proc_t *p = proc_at(i);
    if (p == NULL) continue;
    struct proc_info *out = (struct proc_info *)a1;
    out->pid = (uint64_t)p->pid;
    out->state = (uint64_t)p->state;
    out->caps = p->caps;
    memcpy(out->name, p->name, sizeof(out->name));
    return i + 1;
  }
  return K_OK;
}

kret_t sys_blk_write(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  if (a2 == 0 || a2 > BLK_BOUNCE_SECTORS || !user_ok(a3, a2 * 512)) return K_EINVAL;
  if (g_bounce == 0) return K_ENOMEM;
  memcpy(phys_to_virt(g_bounce), (const void *)a3, a2 * 512);
  if (ahci_write((uint32_t)a0, a1, (uint32_t)a2, g_bounce) != 0) return K_EFAULT;
  return (kret_t)a2;
}

kret_t sys_blk_flush(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  return ahci_flush((uint32_t)a0) == 0 ? K_OK : K_EFAULT;
}

kret_t sys_power(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_POWER)) return K_EPERM;
  switch (a0) {
    case 1:
      kprintf("[power] poweroff\n");
      acpi_poweroff();
      return K_ENOSYS;
    case 2:
      kprintf("[power] reboot\n");
      acpi_reboot();
      return K_ENOSYS;
    default:
      return K_EINVAL;
  }
}

static struct kfile *fd_get(uint64_t fd) {
  if (fd >= PROC_FD_MAX) return NULL;
  struct proc_fd *f = &proc_current()->fds[fd];
  return f->used ? kfile_get(f->file) : NULL;
}

static int fd_free_slot(int from) {
  proc_t *p = proc_current();
  for (int i = from; i < PROC_FD_MAX; i++) {
    if (!p->fds[i].used) return i;
  }
  return -1;
}

static kret_t fd_install(int scheme, uint64_t handle) {
  int fd = fd_free_slot(0);
  int file = fd < 0 ? -1 : kfile_new(scheme, handle);
  if (file < 0) return K_ENOMEM;
  proc_current()->fds[fd] = (struct proc_fd){.used = true, .file = (uint16_t)file};
  return fd;
}

static kret_t path_request(uint32_t op, uint64_t path, uint64_t len, uint64_t arg0) {
  if (len > 4096 || !user_ok(path, len)) return K_EFAULT;
  size_t rest;
  kret_t s = scheme_resolve((const char *)path, len, &rest);
  proc_t *p = proc_current();
  if (s < 0 && p->sreq == 0) return s;
  return scheme_request(p, (int)s, op, 0, arg0, 0, path + rest, len - rest);
}

kret_t sys_open(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  if (p->sreq == 0 && fd_free_slot(0) < 0) return K_ENOMEM;
  if (a1 > 4096 || !user_ok(a0, a1)) return K_EFAULT;
  size_t rest;
  kret_t s = scheme_resolve((const char *)a0, a1, &rest);
  if (s < 0 && p->sreq == 0) return s;
  kret_t r = scheme_request(p, (int)s, SOP_OPEN, 0, a2, 0, a0 + rest, a1 - rest);
  if (r < 0) return r;
  return fd_install((int)s, (uint64_t)r);
}

kret_t sys_read(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  if (a2 > 0 && !user_ok(a1, a2)) return K_EFAULT;
  return scheme_request(proc_current(), f->scheme, SOP_READ, f->handle, 0, 0, a1, a2);
}

kret_t sys_write(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  if (a2 > 0 && !user_ok(a1, a2)) return K_EFAULT;
  return scheme_request(proc_current(), f->scheme, SOP_WRITE, f->handle, 0, 0, a1, a2);
}

kret_t sys_seek(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  return scheme_request(proc_current(), f->scheme, SOP_SEEK, f->handle, a1, a2, 0, 0);
}

kret_t sys_close(ARGS) {
  UNUSED_ARGS;
  if (fd_get(a0) == NULL) return K_EBADCAP;
  struct proc_fd *fd = &proc_current()->fds[a0];
  fd->used = false;
  kfile_release(fd->file);
  return K_OK;
}

kret_t sys_fstat(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  if (!user_ok(a1, 48)) return K_EFAULT;
  return scheme_request(proc_current(), f->scheme, SOP_FSTAT, f->handle, 0, 0, a1, 48);
}

kret_t sys_fsync(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  return scheme_request(proc_current(), f->scheme, SOP_FSYNC, f->handle, 0, 0, 0, 0);
}

kret_t sys_ftruncate(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  return scheme_request(proc_current(), f->scheme, SOP_TRUNCATE, f->handle, a1, 0, 0, 0);
}

kret_t sys_fcall(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  if (a3 > 4096 || (a3 > 0 && !user_ok(a2, a3))) return K_EFAULT;
  return scheme_request(proc_current(), f->scheme, SOP_CALL, f->handle, a1, 0, a2, a3);
}

kret_t sys_dup(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  if (fd_get(a0) == NULL) return K_EBADCAP;
  int fd;
  if (a1 == UINT64_MAX) {
    fd = fd_free_slot((int)(a2 < PROC_FD_MAX ? a2 : PROC_FD_MAX));
    if (fd < 0) return K_ENOMEM;
  } else {
    if (a1 >= PROC_FD_MAX) return K_EINVAL;
    fd = (int)a1;
    if (fd == (int)a0) return fd;
    if (p->fds[fd].used) {
      p->fds[fd].used = false;
      kfile_release(p->fds[fd].file);
    }
  }
  p->fds[fd] = p->fds[a0];
  kfile_ref(p->fds[fd].file);
  return fd;
}

kret_t sys_scheme_fd(ARGS) {
  UNUSED_ARGS;
  if (!scheme_owned_by(a0, proc_current()->pid)) return K_EPERM;
  return fd_install((int)a0 - 1, a1);
}

kret_t sys_proc_spawn(ARGS) {
  UNUSED_ARGS;
  if (a1 == 0 || a1 > SPAWN_IMAGE_MAX || !user_ok(a0, a1)) return K_EINVAL;
  if (a3 == 0 || a3 > 65536 || !user_ok(a2, a3)) return K_EFAULT;
  if (a4 != 0 && !user_ok(a4, PROC_STDIO * sizeof(int32_t))) return K_EFAULT;
  const char *block = (const char *)a2;
  if (a3 < 8) return K_EINVAL;
  struct spawn_args args = {
      .argc = ((const uint32_t *)block)[0],
      .envc = ((const uint32_t *)block)[1],
      .block = block + 8,
      .len = a3 - 8,
      .stdio = (const int32_t *)a4,
  };
  if (args.argc == 0) return K_EINVAL;
  char name[16];
  size_t start = 0, n = 0;
  for (size_t i = 0; i < args.len && args.block[i] != 0; i++) {
    if (args.block[i] == '/' || args.block[i] == ':') start = i + 1;
  }
  while (n + 1 < sizeof(name) && start + n < args.len && args.block[start + n] != 0) {
    name[n] = args.block[start + n];
    n++;
  }
  name[n] = 0;
  uint64_t pages = (a1 + 4095) / 4096;
  uint64_t image = pmm_alloc_pages(pages);
  if (image == 0) return K_ENOMEM;
  memcpy(phys_to_virt(image), (const void *)a0, a1);
  int pid = proc_spawn_user(name, phys_to_virt(image), a1, &args);
  pmm_free_pages(image, pages);
  if (pid == -1) return K_ENOMEM;
  if (pid < 0) return K_E2BIG;
  return pid;
}

kret_t sys_proc_wait(ARGS) {
  UNUSED_ARGS;
  if (a1 != 0 && !user_ok(a1, sizeof(int32_t))) return K_EFAULT;
  int code = 0;
  int64_t r = proc_wait_child((int)(int64_t)a0, (a2 & 1) != 0, &code);
  if (r == -2) return K_RETRY;
  if (r == -1) return K_EINVAL;
  if (r > 0 && a1 != 0) *(int32_t *)a1 = code;
  return r == 0 ? K_EAGAIN : r;
}

kret_t sys_proc_kill(ARGS) {
  UNUSED_ARGS;
  int r = proc_kill((int)a0, (int)a1);
  return r == 0 ? K_OK : r == -1 ? K_EINVAL : K_EPERM;
}

kret_t sys_vm_protect(ARGS) {
  UNUSED_ARGS;
  if ((a0 & 4095) || a1 == 0 || !user_ok(a0, a1)) return K_EINVAL;
  uint64_t flags = ((a2 & 2) ? VMM_WRITE : 0) | ((a2 & 4) ? VMM_EXEC : 0);
  return vmm_protect_in(proc_current()->space, a0, (a1 + 4095) & ~4095ULL, flags) ? K_OK : K_ENOMEM;
}

kret_t sys_fs_base(ARGS) {
  UNUSED_ARGS;
  if (a0 >= USER_SPACE_END) return K_EINVAL;
  proc_set_fs_base(a0);
  return K_OK;
}

kret_t sys_unlink(ARGS) {
  UNUSED_ARGS;
  return path_request(SOP_UNLINK, a0, a1, 0);
}

kret_t sys_mkdir(ARGS) {
  UNUSED_ARGS;
  return path_request(SOP_MKDIR, a0, a1, 0);
}

kret_t sys_rename(ARGS) {
  UNUSED_ARGS;
  return path_request(SOP_RENAME, a0, a1, 0);
}

kret_t sys_scheme_create(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, a1)) return K_EFAULT;
  return scheme_create((const char *)a0, a1, proc_current()->pid);
}

kret_t sys_scheme_recv(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct scheme_packet))) return K_EFAULT;
  if (a3 > 0 && !user_ok(a2, a3)) return K_EFAULT;
  return scheme_recv(proc_current(), a0, (struct scheme_packet *)a1, (uint8_t *)a2, a3, (a4 & 1) != 0);
}

kret_t sys_scheme_reply(ARGS) {
  UNUSED_ARGS;
  if (a3 > 0 && !user_ok(a2, a3)) return K_EFAULT;
  return scheme_reply(proc_current(), a0, (int64_t)a1, (const uint8_t *)a2, a3);
}

kret_t sys_scheme_list(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, a1)) return K_EFAULT;
  return scheme_list((char *)a0, a1);
}
