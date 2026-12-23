#include "ksys.h"
#include "fbcon.h"
#include "arch.h"
#include "console.h"
#include "ksyms.h"
#include "dev/blk.h"
#include "dev/fb.h"
#include "dev/input.h"
#include "dev/devio.h"
#include "dev/pci.h"
#include "dev/usb.h"
#include "dev/pktdev.h"
#include "dev/acpi.h"
#include "kipc.h"
#include "kscheme.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "power.h"
#include "proc.h"
#include "smp.h"
#include "kosix.h"
#include "spinlock.h"
#include "syscall_nr.h"

#define ARGS uint64_t a0, uint64_t a1, uint64_t a2, uint64_t a3, uint64_t a4, uint64_t a5
#define UNUSED_ARGS (void)a0; (void)a1; (void)a2; (void)a3; (void)a4; (void)a5
#define BLK_BOUNCE_SECTORS 128
#define NS_PER_TICK (1000000000ULL / PROC_TICK_HZ)
#define SPAWN_IMAGE_MAX (64ULL << 20)
#define FCALL_MAX (1ULL << 20)

struct sysinfo {
  uint64_t mem_total;
  uint64_t mem_free;
  uint64_t uptime_ns;
  uint64_t procs;
  uint64_t cpus;
  char version[48];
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
  uint64_t va = p->group->mmap_next;
  size = (size + 4095) & ~4095ULL;
  if (!vmm_map_in(p->space, va, phys, size, flags | VMM_READ | VMM_USER)) return 0;
  p->group->mmap_next += size + 4096;
  return va;
}

kret_t sys_exit(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  /* system services (started by the kernel) should never fail */
  if ((int)a0 != 0 && p->parent == 0) crash_process(p, NULL, NULL, (int)a0);
  proc_kill_current((int)a0);
  return K_OK;
}

static bool user_word(uint64_t va) { return user_ok(va, 4) && (va & 3) == 0; }

/* a0 = entry, a1 = stack, a2 = TLS base, a3 = word receiving the new tid,
   a4 = word cleared and woken when the thread exits */
kret_t sys_thread_create(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a0, 1) || !user_ok(a1, 1) || a2 >= USER_SPACE_END) return K_EINVAL;
  if ((a3 != 0 && !user_word(a3)) || (a4 != 0 && !user_word(a4))) return K_EFAULT;
  int tid = proc_spawn_thread(a0, a1, a2, a4);
  if (tid < 0) return K_ENOMEM;
  if (a3 != 0) *(volatile uint32_t *)a3 = (uint32_t)tid;
  return tid;
}

kret_t sys_thread_exit(ARGS) {
  UNUSED_ARGS;
  proc_exit_thread((int)a0);
  return K_OK;
}

kret_t sys_thread_clear_tid(ARGS) {
  UNUSED_ARGS;
  if (a0 != 0 && !user_word(a0)) return K_EFAULT;
  proc_t *p = proc_current();
  p->clear_tid = a0;
  return p->pid;
}

static uint64_t futex_key(uint64_t va) {
  if (!user_word(va)) return 0;
  return vmm_backing(proc_current()->space, va);
}

/* a0 = word, a1 = expected value, a2 = timeout in ns (0 = none) */
kret_t sys_futex_wait(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  if (p->futex_woken) {
    p->futex_woken = false;
    return K_OK;
  }
  uint64_t key = futex_key(a0);
  if (key == 0) return K_EFAULT;
  if (*(volatile uint32_t *)a0 != (uint32_t)a1) return K_EAGAIN;
  return block_until(W_FUTEX, key, a2 == 0 ? UINT64_MAX : a2);
}

/* a0 = word, a1 = how many waiters to wake */
kret_t sys_futex_wake(ARGS) {
  UNUSED_ARGS;
  uint64_t key = futex_key(a0);
  if (key == 0) return K_EFAULT;
  return proc_futex_wake(key, (uint32_t)a1);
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
  return proc_current()->group->pid;
}

kret_t sys_gettid(ARGS) {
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
  return (kret_t)tsc_ns();
}

kret_t sys_clock_realtime(ARGS) {
  UNUSED_ARGS;
  return (kret_t)(g_boot_unix * 1000000000ULL + time_ns());
}

#define VM_MAP_KEEP 0x100
#define VM_MAP_MAX (64ULL << 30)

static uint64_t protection(uint64_t prot) {
  return ((prot & 1) ? VMM_READ : 0) | ((prot & 2) ? VMM_WRITE : 0) | ((prot & 4) ? VMM_EXEC : 0);
}

static bool range_free(uint64_t space, uint64_t va, uint64_t size) {
  for (uint64_t off = 0; off < size; off += 4096) {
    if (vmm_is_mapped(space, va + off)) return false;
  }
  return true;
}

/* a0 = fixed address (0 = anywhere), a1 = size, a2 = protection bits (1 = read,
   2 = write, 4 = exec, none = no access). Pages get a frame on first touch.
   A fixed mapping replaces whatever was mapped in its range, unless VM_MAP_KEEP
   is set: then an occupied range fails with K_EEXIST. */
kret_t sys_vm_map(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  uint64_t size = (a1 + 4095) & ~4095ULL;
  if (size == 0 || size > VM_MAP_MAX) return K_EINVAL;
  bool fixed = a0 != 0;
  if (fixed && ((a0 & 4095) || !user_ok(a0, size))) return K_EINVAL;
  uint64_t va = fixed ? a0 : p->group->mmap_next;
  if (fixed && (a2 & VM_MAP_KEEP) && !range_free(p->space, va, size)) return K_EEXIST;
  if (fixed) vmm_unmap_in(p->space, va, size);
  if (!vmm_reserve_in(p->space, va, size, protection(a2))) {
    vmm_unmap_in(p->space, va, size);
    return K_ENOMEM;
  }
  if (!fixed) {
    p->group->mmap_next += size + 4096;
  } else if (va + size > p->group->mmap_next && va >= PROC_MMAP_BASE) {
    p->group->mmap_next = va + size + 4096;
  }
  return (kret_t)va;
}

kret_t sys_vm_query(ARGS) {
  UNUSED_ARGS;
  if ((a0 & 4095) || !user_ok(a0, a1)) return K_EINVAL;
  for (uint64_t off = 0; off < a1; off += 4096) {
    if (!vmm_is_mapped(proc_current()->space, a0 + off)) return 0;
  }
  return 1;
}

kret_t sys_fault_entry(ARGS) {
  UNUSED_ARGS;
  if (a0 >= USER_SPACE_END) return K_EINVAL;
  proc_current()->group->fault_entry = a0;
  return K_OK;
}

kret_t sys_foreign_entry(ARGS) {
  UNUSED_ARGS;
  if (a0 >= USER_SPACE_END) return K_EINVAL;
  proc_current()->group->foreign_entry = a0;
  return K_OK;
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
  return ep_create((const char *)a0, a1, proc_current()->group->pid);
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
  kret_t r = ipc_try_recv(a0, p->group->pid, (struct ipc_msg *)a1);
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
    if (p->group->shm[i].id == 0) slot = &p->group->shm[i];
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
    struct proc_shm *s = &p->group->shm[i];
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
  return ep_destroy(a0, proc_current()->group->pid);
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
  fbcon_release();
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
    uint32_t mask = (uint32_t)a1 & VT_ALL;
    if (mask == 0) return K_EINVAL;
    proc_current()->vt_mask = mask;
    return K_OK;
  }
  case VT_ALLOW:
    if (!has_cap(CAP_INPUT)) return K_EPERM;
    return vt_allow((uint32_t)a1) == 0 ? K_OK : K_EINVAL;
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

kret_t sys_usb_list(ARGS) {
  UNUSED_ARGS;
  if (a1 > 64 || !user_ok(a0, a1 * sizeof(struct usb_info))) return K_EFAULT;
  return (kret_t)usb_list((struct usb_info *)a0, a1);
}

kret_t sys_pkt_list(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a1 > PKT_MAX_DEVS || !user_ok(a0, a1 * sizeof(struct pkt_info))) return K_EFAULT;
  struct pkt_info list[PKT_MAX_DEVS];
  size_t n = pkt_list(list, a1);
  memcpy((void *)a0, list, n * sizeof(struct pkt_info));
  return (kret_t)n;
}

/* a0 handle, a1 packet type, a2 data, a3 length */
kret_t sys_pkt_send(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a3 == 0 || a3 > PKT_MAX_LEN || !user_ok(a2, a3)) return K_EFAULT;
  uint8_t buf[PKT_MAX_LEN];
  memcpy(buf, (const void *)a2, a3);
  int64_t rc = pkt_send(a0, (uint8_t)a1, buf, (uint32_t)a3);
  return rc == 0 ? K_OK : rc == -2 ? K_EDEAD : rc == -3 ? K_EAGAIN : K_EINVAL;
}

/* a0 handle, a1 buffer, a2 capacity; returns len | type << 32, 0 when empty */
kret_t sys_pkt_recv(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a2 == 0 || !user_ok(a1, a2)) return K_EFAULT;
  uint8_t buf[PKT_MAX_LEN];
  int64_t rc = pkt_recv(a0, buf, a2 < PKT_MAX_LEN ? (uint32_t)a2 : PKT_MAX_LEN);
  if (rc == -2) return K_EDEAD;
  if (rc > 0) memcpy((void *)a1, buf, (size_t)(rc & 0xFFFFFFFF));
  return rc;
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

/* Chipset MMIO outside PCI BARs (ACPI-enumerated controllers such as AMD
 * FCH I2C): only the fixed 0xFE000000 window, without the IOAPIC and LAPIC. */
static bool chipset_mmio(uint64_t phys, uint64_t len) {
  uint64_t end = phys + len;
  if ((phys & (PAGE_SIZE - 1)) || len == 0 || len > 0x10000 || end < phys) return false;
  if (phys < 0xFE000000ULL || end > 0xFF000000ULL) return false;
  return end <= 0xFEC00000ULL || (phys >= 0xFED00000ULL && end <= 0xFEE00000ULL);
}

kret_t sys_dev_map(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a0 == DEV_MAP_PHYS) {
    if (!chipset_mmio(a1, a2)) return K_EINVAL;
    uint64_t va = map_phys(a1, a2, VMM_WRITE | VMM_NOCACHE);
    return va ? (kret_t)va : K_ENOMEM;
  }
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
  proc_t *p = proc_current()->group;
  switch (a0) {
  case IRQ_CLAIM:
    return irq_claim((unsigned)a1, p->pid) == 0 ? K_OK : K_EINVAL;
  case IRQ_RELEASE:
    return irq_release((unsigned)a1, p->pid) == 0 ? K_OK : K_EINVAL;
  case IRQ_CLAIM_MSI: {
    int line = irq_claim_msi((uint32_t)a1, p->pid);
    return line < 0 ? K_EINVAL : (kret_t)line;
  }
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
  if (a0 < INPUT_KEY || a0 > INPUT_GESTURE || a0 == INPUT_VT) return K_EINVAL;
  input_push((uint8_t)a0, (uint16_t)a1, (int32_t)a2);
  return K_OK;
}

kret_t sys_blk_info(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  if (!user_ok(a1, sizeof(struct blk_info))) return K_EFAULT;
  struct blk_info info;
  if (blk_info((uint32_t)a0, &info) != 0) return K_EINVAL;
  memcpy((void *)a1, &info, sizeof(info));
  return K_OK;
}

kret_t sys_blk_read(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  if (a2 == 0 || a2 > BLK_BOUNCE_SECTORS || !user_ok(a3, a2 * 512)) return K_EINVAL;
  if (g_bounce == 0) return K_ENOMEM;
  if (blk_read((uint32_t)a0, a1, (uint32_t)a2, g_bounce) != 0) return K_EFAULT;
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
  for (int i = 0; i < PROC_MAX; i++) {
    proc_t *p = proc_at(i);
    if (p != NULL && p->group == p && !p->idle) out->procs++;
  }
  out->cpus = cpu_count();
  ksnprintf(out->version, sizeof(out->version), "%s", KOSIX_VERSION_FULL);
  return K_OK;
}

struct proc_info {
  uint64_t pid;
  uint64_t state;
  uint64_t caps;
  char name[16];
  uint64_t parent;
  uint32_t uid;
  uint32_t gid;
  uint64_t threads;
  uint64_t cpu_ns;
  uint64_t started_ns;
  int64_t nice;
};

kret_t sys_proc_info(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct proc_info))) return K_EFAULT;
  for (int i = (int)a0; i < PROC_MAX; i++) {
    proc_t *p = proc_at(i);
    if (p == NULL || p->group != p) continue;
    struct proc_info *out = (struct proc_info *)a1;
    out->pid = (uint64_t)p->pid;
    out->state = (uint64_t)p->state;
    out->caps = p->caps;
    memcpy(out->name, p->name, sizeof(out->name));
    out->parent = (uint64_t)p->group->parent;
    out->uid = p->group->cred.uid;
    out->gid = p->group->cred.gid;
    out->threads = p->group == p ? p->threads : 0;
    out->cpu_ns = proc_cpu_ns(p);
    out->started_ns = p->started * (1000000000ULL / PROC_TICK_HZ);
    out->nice = p->se.nice;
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
  int32_t rc = blk_write((uint32_t)a0, a1, (uint32_t)a2, g_bounce);
  if (rc == -2) return K_EPERM;
  if (rc != 0) return K_EFAULT;
  return (kret_t)a2;
}

kret_t sys_blk_unlock(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  return blk_unlock((uint32_t)a0) == 0 ? K_OK : K_EINVAL;
}

kret_t sys_blk_flush(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  return blk_flush((uint32_t)a0) == 0 ? K_OK : K_EFAULT;
}

enum { POWER_OP_OFF = 1, POWER_OP_REBOOT, POWER_OP_INFO, POWER_OP_PROFILE, POWER_OP_DEEP_IDLE, POWER_OP_WAKERS };

static kret_t list_wakers(uint64_t buf, uint64_t max) {
  if (max > PROC_MAX || !user_ok(buf, max * sizeof(struct power_waker))) return K_EFAULT;
  struct power_waker *out = (struct power_waker *)buf;
  uint64_t n = 0;
  for (int i = 0; i < PROC_MAX && n < max; i++) {
    proc_t *p = proc_at(i);
    if (p == NULL || p->timer_wakeups == 0) continue;
    out[n] = (struct power_waker){.pid = (uint32_t)p->pid, .wakeups = p->timer_wakeups};
    memcpy(out[n].name, p->name, sizeof(out[n].name));
    n++;
  }
  return (kret_t)n;
}

static bool may_tune_power(void) { return has_cap(CAP_POWER) || cred_is_root(&proc_current()->cred); }

kret_t sys_power(ARGS) {
  UNUSED_ARGS;
  switch (a0) {
    case POWER_OP_INFO:
      if (!user_ok(a1, sizeof(struct power_info))) return K_EFAULT;
      power_get_info((struct power_info *)a1);
      return K_OK;
    case POWER_OP_WAKERS:
      return list_wakers(a1, a2);
    case POWER_OP_PROFILE:
      if (!may_tune_power()) return K_EPERM;
      return power_set_profile((uint32_t)a1) == 0 ? K_OK : K_EINVAL;
    case POWER_OP_DEEP_IDLE:
      if (!may_tune_power()) return K_EPERM;
      return power_set_deep_idle(a1 != 0) == 0 ? K_OK : K_ENOSYS;
  }
  if (!has_cap(CAP_POWER)) return K_EPERM;
  switch (a0) {
    case POWER_OP_OFF:
      kprintf("[power] poweroff\n");
      acpi_poweroff();
      return K_ENOSYS;
    case POWER_OP_REBOOT:
      kprintf("[power] reboot\n");
      acpi_reboot();
      return K_ENOSYS;
    default:
      return K_EINVAL;
  }
}

static struct kfile *fd_get(uint64_t fd) {
  if (fd >= PROC_FD_MAX) return NULL;
  struct proc_fd *f = &proc_current()->group->fds[fd];
  return f->used ? kfile_get(f->file) : NULL;
}

static int fd_free_slot(int from) {
  proc_t *p = proc_current();
  for (int i = from; i < PROC_FD_MAX; i++) {
    if (!p->group->fds[i].used) return i;
  }
  return -1;
}

static kret_t fd_install(int scheme, uint64_t handle) {
  int fd = fd_free_slot(0);
  int file = fd < 0 ? -1 : kfile_new(scheme, handle);
  if (file < 0) return K_ENOMEM;
  proc_current()->group->fds[fd] = (struct proc_fd){.used = true, .file = (uint16_t)file};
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

/* Positional I/O: the daemon uses a1 as the offset for this one request and
   leaves the handle's own position alone, so threads sharing a descriptor
   cannot disturb each other. */
#define AT_OFFSET 1

kret_t sys_pread(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  if (a2 > 0 && !user_ok(a1, a2)) return K_EFAULT;
  return scheme_request(proc_current(), f->scheme, SOP_READ, f->handle, a3, AT_OFFSET, a1, a2);
}

kret_t sys_pwrite(ARGS) {
  UNUSED_ARGS;
  struct kfile *f = fd_get(a0);
  if (f == NULL) return K_EBADCAP;
  if (a2 > 0 && !user_ok(a1, a2)) return K_EFAULT;
  return scheme_request(proc_current(), f->scheme, SOP_WRITE, f->handle, a3, AT_OFFSET, a1, a2);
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
  struct proc_fd *fd = &proc_current()->group->fds[a0];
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
  if (a3 > FCALL_MAX || (a3 > 0 && !user_ok(a2, a3))) return K_EFAULT;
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
    if (p->group->fds[fd].used) {
      p->group->fds[fd].used = false;
      kfile_release(p->group->fds[fd].file);
    }
  }
  p->group->fds[fd] = p->group->fds[a0];
  kfile_ref(p->group->fds[fd].file);
  return fd;
}

/* Passing open files between processes (SCM_RIGHTS): the sender parks a
 * reference under an unguessable token and sends the token itself; the
 * receiver claims it as a new fd. Unclaimed parcels give way to new ones
 * after FD_PARCEL_MAX, oldest first. */
#define FD_PARCEL_MAX 256

struct fd_parcel {
  uint64_t token;
  uint16_t file;
  bool used;
};

static struct fd_parcel g_parcels[FD_PARCEL_MAX];
static unsigned g_parcel_next;
static uint64_t g_parcel_state;
static spinlock_t g_parcel_lock = SPINLOCK_INIT;

static uint64_t parcel_token(void) {
  g_parcel_state += 0x9E3779B97F4A7C15ULL ^ tsc_read();
  uint64_t z = g_parcel_state;
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
  z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
  z ^= z >> 31;
  return z ? z : 1;
}

kret_t sys_fd_pass(ARGS) {
  UNUSED_ARGS;
  proc_t *p = proc_current();
  if (a0 == FD_PASS_PARK) {
    if (fd_get(a1) == NULL) return K_EBADCAP;
    uint16_t file = p->group->fds[a1].file;
    kfile_ref(file);
    spin_lock(&g_parcel_lock);
    struct fd_parcel *slot = &g_parcels[g_parcel_next++ % FD_PARCEL_MAX];
    uint16_t evicted = slot->used ? slot->file : 0;
    bool had = slot->used;
    *slot = (struct fd_parcel){.token = parcel_token(), .file = file, .used = true};
    uint64_t token = slot->token;
    spin_unlock(&g_parcel_lock);
    if (had) kfile_release(evicted);
    return (kret_t)(token & 0x7FFFFFFFFFFFFFFFULL);
  }
  if (a0 == FD_PASS_CLAIM) {
    int fd = fd_free_slot(0);
    if (fd < 0) return K_ENOMEM;
    spin_lock(&g_parcel_lock);
    for (unsigned i = 0; i < FD_PARCEL_MAX; i++) {
      struct fd_parcel *slot = &g_parcels[i];
      if (slot->used && (slot->token & 0x7FFFFFFFFFFFFFFFULL) == a1) {
        slot->used = false;
        p->group->fds[fd] = (struct proc_fd){.used = true, .file = slot->file};
        spin_unlock(&g_parcel_lock);
        return fd;
      }
    }
    spin_unlock(&g_parcel_lock);
    return K_EINVAL;
  }
  return K_EINVAL;
}

kret_t sys_scheme_fd(ARGS) {
  UNUSED_ARGS;
  if (!scheme_owned_by(a0, proc_current()->group->pid)) return K_EPERM;
  return fd_install((int)a0 - 1, a1);
}

static kret_t spawn_args_from(uint64_t block, uint64_t len, struct spawn_args *args) {
  if (len < 8 || len > 65536 || !user_ok(block, len)) return K_EFAULT;
  const char *at = (const char *)block;
  *args = (struct spawn_args){
      .argc = ((const uint32_t *)at)[0],
      .envc = ((const uint32_t *)at)[1],
      .block = at + 8,
      .len = len - 8,
  };
  return args->argc == 0 ? K_EINVAL : K_OK;
}

static size_t basename_at(const struct spawn_args *args, size_t from) {
  size_t start = from;
  for (size_t i = from; i < args->len && args->block[i] != 0; i++) {
    if (args->block[i] == '/' || args->block[i] == ':') start = i + 1;
  }
  return start;
}

/* Dynamic programs are started as "ld-musl-x86_64.so.1 <program> <args>":
   the process is named after the program, not after the loader. */
static void program_name(const struct spawn_args *args, char name[16]) {
  static const char loader[] = "ld-musl-";
  size_t start = basename_at(args, 0), n = 0;
  if (args->argc > 1 && args->len > start + sizeof(loader) - 1 && memcmp(args->block + start, loader, sizeof(loader) - 1) == 0) {
    size_t next = start;
    while (next < args->len && args->block[next] != 0) next++;
    if (next + 1 < args->len && args->block[next + 1] != 0) start = basename_at(args, next + 1);
  }
  while (n + 1 < 16 && start + n < args->len && args->block[start + n] != 0) {
    name[n] = args->block[start + n];
    n++;
  }
  name[n] = 0;
}

static uint64_t copy_image(uint64_t image, uint64_t size) {
  uint64_t phys = pmm_alloc_pages((size + 4095) / 4096);
  if (phys != 0) memcpy(phys_to_virt(phys), (const void *)image, size);
  return phys;
}

kret_t sys_proc_spawn(ARGS) {
  UNUSED_ARGS;
  if (a1 == 0 || a1 > SPAWN_IMAGE_MAX || !user_ok(a0, a1)) return K_EINVAL;
  uint64_t nfds = a5 == 0 ? PROC_STDIO : a5;
  if (nfds > PROC_FD_MAX) return K_EINVAL;
  if (a4 != 0 && !user_ok(a4, nfds * sizeof(int32_t))) return K_EFAULT;
  struct spawn_args args;
  kret_t r = spawn_args_from(a2, a3, &args);
  if (r != K_OK) return r;
  args.fds = (const int32_t *)a4;
  args.nfds = (uint32_t)nfds;
  char name[16];
  program_name(&args, name);
  uint64_t image = copy_image(a0, a1);
  if (image == 0) return K_ENOMEM;
  int pid = proc_spawn_user(name, phys_to_virt(image), a1, &args);
  pmm_free_pages(image, (a1 + 4095) / 4096);
  if (pid == -1) return K_ENOMEM;
  if (pid < 0) return K_E2BIG;
  return pid;
}

kret_t sys_fork(ARGS) {
  UNUSED_ARGS;
  int pid = proc_fork();
  return pid < 0 ? K_ENOMEM : pid;
}

kret_t sys_exec(ARGS) {
  UNUSED_ARGS;
  if (a1 == 0 || a1 > SPAWN_IMAGE_MAX || !user_ok(a0, a1)) return K_EINVAL;
  struct spawn_args args;
  kret_t r = spawn_args_from(a2, a3, &args);
  if (r != K_OK) return r;
  char name[16];
  program_name(&args, name);
  uint64_t image = copy_image(a0, a1);
  if (image == 0) return K_ENOMEM;
  int rc = proc_exec(name, phys_to_virt(image), a1, &args);
  pmm_free_pages(image, (a1 + 4095) / 4096);
  if (rc == -4) return K_RETRY;
  if (rc == -3) return K_EAGAIN;
  if (rc == -2) return K_E2BIG;
  return rc < 0 ? K_ENOMEM : K_OK;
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
  return vmm_protect_in(proc_current()->space, a0, (a1 + 4095) & ~4095ULL, protection(a2)) ? K_OK : K_ENOMEM;
}

kret_t sys_fs_base(ARGS) {
  UNUSED_ARGS;
  if (a0 >= USER_SPACE_END) return K_EINVAL;
  proc_set_fs_base(a0);
  return K_OK;
}

/* a0 = new GS base, or UINT64_MAX to read the current one */
kret_t sys_gs_base(ARGS) {
  UNUSED_ARGS;
  if (a0 == UINT64_MAX) return (kret_t)proc_current()->gs_base;
  if (a0 >= USER_SPACE_END) return K_EINVAL;
  proc_set_gs_base(a0);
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
  return scheme_create((const char *)a0, a1, proc_current()->group->pid);
}

/* Flags of sys_scheme_recv's fifth argument: bit 0 non-blocking, bit 1 timeout in a5. */
#define SCHEME_RECV_TIMEOUT 2u

kret_t sys_scheme_recv(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct scheme_packet))) return K_EFAULT;
  if (a3 > 0 && !user_ok(a2, a3)) return K_EFAULT;
  uint64_t timeout_ns = (a4 & SCHEME_RECV_TIMEOUT) ? a5 : 0;
  return scheme_recv(proc_current(), a0, (struct scheme_packet *)a1, (uint8_t *)a2, a3, (a4 & 1) != 0, timeout_ns);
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

kret_t sys_blk_count(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_BLK)) return K_EPERM;
  return (kret_t)blk_count();
}

/* a0 = pid (0 = self), a1 = policy, a2 = RT priority or nice. Raising
   priority (RT or negative nice) is reserved to system services. */
kret_t sys_sched_set(ARGS) {
  UNUSED_ARGS;
  proc_t *me = proc_current();
  proc_t *p = a0 == 0 ? me : proc_alive((int)a0);
  if (p == NULL) return K_EINVAL;
  bool privileged = me->caps != 0 || cred_is_root(&me->group->cred);
  bool own = p->group->cred.uid == me->group->cred.uid && !cred_is_root(&p->group->cred);
  if (p != me && p->parent != me->group->pid && !own && !privileged) return K_EPERM;
  int policy = (int)a1;
  int prio = (int)(int64_t)a2;
  if ((sched_policy_rt(policy) || prio < 0) && !privileged) return K_EPERM;
  return sched_setscheduler(p, policy, prio) == 0 ? K_OK : K_EINVAL;
}

kret_t sys_sched_get(ARGS) {
  UNUSED_ARGS;
  proc_t *p = a0 == 0 ? proc_current() : proc_alive((int)a0);
  if (p == NULL) return K_EINVAL;
  if (!user_ok(a1, sizeof(struct sched_param))) return K_EFAULT;
  struct sched_param prm;
  sched_getparam(p, &prm);
  memcpy((void *)a1, &prm, sizeof(prm));
  return K_OK;
}

/* Physically contiguous, zeroed memory for device DMA. a0 = bytes,
   a1 = user pointer receiving the physical address. Returns the mapping. */
kret_t sys_dma_alloc(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  uint64_t size = (a0 + 4095) & ~4095ULL;
  if (size == 0 || size > (4ULL << 20) || !user_ok(a1, 8)) return K_EINVAL;
  uint64_t pages = size / 4096;
  uint64_t phys = pmm_alloc_pages_zeroed(pages);
  if (phys == 0) return K_ENOMEM;
  proc_t *p = proc_current();
  uint64_t va = p->group->mmap_next;
  if (!vmm_map_in(p->space, va, phys, size, VMM_READ | VMM_WRITE | VMM_USER | VMM_OWNED)) {
    pmm_free_pages(phys, pages);
    return K_ENOMEM;
  }
  p->group->mmap_next += size + 4096;
  memcpy((void *)a1, &phys, 8);
  return (kret_t)va;
}

/* Copy of an ACPI table for drivers that need firmware descriptions
   (I2C devices, GPIOs). a0 = signature (4 ASCII bytes, little endian),
   a1 = index among tables with that signature, a2 = buffer, a3 = size.
   Returns the full table length; copies at most a3 bytes. */
kret_t sys_acpi_table(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV)) return K_EPERM;
  if (a3 != 0 && !user_ok(a2, a3)) return K_EFAULT;
  char sig[4];
  for (int i = 0; i < 4; i++) sig[i] = (char)(a0 >> (8 * i));
  const uint8_t *t = acpi_table_nth(sig, (unsigned)a1);
  if (t == NULL) return K_EINVAL;
  uint32_t len;
  memcpy(&len, t + 4, 4);
  uint64_t n = a3 < len ? a3 : len;
  if (n) memcpy((void *)a2, t, n);
  return (kret_t)len;
}

/* Physical address of a shared memory segment the caller has mapped, so a
   device driver can point hardware (GPU page tables, DMA) at it. Segments
   are physically contiguous. a0 = shm id, a1 = user pointer for the
   address; returns the segment size. */
kret_t sys_klog(ARGS) {
  UNUSED_ARGS;
  if (a1 == 0) return 0;
  if (a1 > 128 * 1024) a1 = 128 * 1024;
  if (!user_ok(a0, a1)) return K_EINVAL;
  return (kret_t)klog_read((char *)a0, a1);
}

kret_t sys_shm_phys(ARGS) {
  UNUSED_ARGS;
  if (!has_cap(CAP_DEV) || !user_ok(a1, 8)) return K_EPERM;
  proc_t *p = proc_current();
  bool mapped = false;
  for (int i = 0; i < PROC_SHM_MAX; i++) {
    if (p->group->shm[i].id != 0 && p->group->shm[i].id == a0) mapped = true;
  }
  if (!mapped) return K_EPERM;
  uint64_t phys, size;
  kret_t r = shm_info(a0, &phys, &size);
  if (r != K_OK) return r;
  memcpy((void *)a1, &phys, 8);
  return (kret_t)size;
}

kret_t sys_cred_get(ARGS) {
  UNUSED_ARGS;
  proc_t *p = a0 == 0 ? proc_current() : proc_alive((int)a0);
  if (p == NULL) return K_EINVAL;
  if (!user_ok(a1, sizeof(struct cred))) return K_EFAULT;
  *(struct cred *)a1 = p->group->cred;
  return K_OK;
}

/* a0 = pid (0 = self), a1 = struct cred *, a2 = flags (CRED_NEXT_SPAWN:
   the credentials of the next process this one spawns). */
kret_t sys_cred_set(ARGS) {
  UNUSED_ARGS;
  if (!user_ok(a1, sizeof(struct cred))) return K_EFAULT;
  struct cred c = *(const struct cred *)a1;
  int r = proc_set_cred((int)a0, &c, (uint32_t)a2);
  return r == 0 ? K_OK : r == -1 ? K_EINVAL : K_EPERM;
}

/* a0 = capability bits for the next process this one spawns; only bits
   the caller holds itself pass (a driver manager starting drivers). */
kret_t sys_spawn_caps(ARGS) {
  UNUSED_ARGS;
  proc_t *me = proc_current()->group;
  if (a0 & ~(uint64_t)me->caps) return K_EPERM;
  me->spawn_caps = (uint32_t)a0;
  me->spawn_caps_set = true;
  return K_OK;
}

kret_t sys_getppid(ARGS) {
  UNUSED_ARGS;
  return proc_current()->group->parent;
}
