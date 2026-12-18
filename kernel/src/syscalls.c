#include "syscall_nr.h"
#include "kerr.h"
#include "ksys.h"
#include "proc.h"
#include "trapframe.h"
#include "fault.h"

typedef kret_t (*sys_fn)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);

static kret_t sys_nosys(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    (void)a; (void)b; (void)c; (void)d; (void)e; (void)f;
    return K_ENOSYS;
}

#define SYSCALL(name) extern kret_t name(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t)

SYSCALL(sys_exit);
SYSCALL(sys_yield);
SYSCALL(sys_debug_write);
SYSCALL(sys_getpid);
SYSCALL(sys_sleep_ns);
SYSCALL(sys_time_ns);
SYSCALL(sys_vm_map);
SYSCALL(sys_vm_unmap);
SYSCALL(sys_ep_create);
SYSCALL(sys_ep_lookup);
SYSCALL(sys_ipc_send);
SYSCALL(sys_ipc_recv);
SYSCALL(sys_ipc_call);
SYSCALL(sys_ipc_reply);
SYSCALL(sys_shm_create);
SYSCALL(sys_shm_map);
SYSCALL(sys_fb_info);
SYSCALL(sys_fb_map);
SYSCALL(sys_input_read);
SYSCALL(sys_blk_info);
SYSCALL(sys_blk_read);
SYSCALL(sys_clock_realtime);
SYSCALL(sys_sysinfo);
SYSCALL(sys_blk_write);
SYSCALL(sys_blk_flush);
SYSCALL(sys_power);
SYSCALL(sys_proc_info);
SYSCALL(sys_scheme_create);
SYSCALL(sys_scheme_recv);
SYSCALL(sys_scheme_reply);
SYSCALL(sys_scheme_list);
SYSCALL(sys_open);
SYSCALL(sys_read);
SYSCALL(sys_write);
SYSCALL(sys_seek);
SYSCALL(sys_close);
SYSCALL(sys_fstat);
SYSCALL(sys_fsync);
SYSCALL(sys_unlink);
SYSCALL(sys_mkdir);
SYSCALL(sys_rename);
SYSCALL(sys_dup);
SYSCALL(sys_scheme_fd);
SYSCALL(sys_fcall);
SYSCALL(sys_ftruncate);
SYSCALL(sys_fs_base);
SYSCALL(sys_vt);
SYSCALL(sys_shm_unmap);
SYSCALL(sys_ep_destroy);
SYSCALL(sys_pci_list);
SYSCALL(sys_usb_list);
SYSCALL(sys_pkt_list);
SYSCALL(sys_pkt_send);
SYSCALL(sys_pkt_recv);
SYSCALL(sys_fd_pass);
SYSCALL(sys_gs_base);
SYSCALL(sys_spawn_caps);
SYSCALL(sys_pci_cfg);
SYSCALL(sys_dev_map);
SYSCALL(sys_pio);
SYSCALL(sys_irq);
SYSCALL(sys_input_push);
SYSCALL(sys_proc_spawn);
SYSCALL(sys_proc_wait);
SYSCALL(sys_proc_kill);
SYSCALL(sys_vm_protect);
SYSCALL(sys_sched_set);
SYSCALL(sys_sched_get);
SYSCALL(sys_dma_alloc);
SYSCALL(sys_blk_count);
SYSCALL(sys_acpi_table);
SYSCALL(sys_shm_phys);
SYSCALL(sys_klog);
SYSCALL(sys_gettid);
SYSCALL(sys_thread_create);
SYSCALL(sys_thread_exit);
SYSCALL(sys_futex_wait);
SYSCALL(sys_futex_wake);
SYSCALL(sys_thread_clear_tid);
SYSCALL(sys_fork);
SYSCALL(sys_exec);
SYSCALL(sys_vm_query);
SYSCALL(sys_fault_entry);
SYSCALL(sys_foreign_entry);
SYSCALL(sys_blk_unlock);
SYSCALL(sys_pread);
SYSCALL(sys_pwrite);
SYSCALL(sys_cred_get);
SYSCALL(sys_cred_set);
SYSCALL(sys_getppid);

#if defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Woverride-init"
#endif
static sys_fn table[SYS_COUNT] = {
    [0 ... SYS_COUNT - 1] = sys_nosys,
    [SYS_EXIT] = sys_exit,
    [SYS_YIELD] = sys_yield,
    [SYS_DEBUG_WRITE] = sys_debug_write,
    [SYS_GETPID] = sys_getpid,
    [SYS_SLEEP_NS] = sys_sleep_ns,
    [SYS_TIME_NS] = sys_time_ns,
    [SYS_VM_MAP] = sys_vm_map,
    [SYS_VM_UNMAP] = sys_vm_unmap,
    [SYS_EP_CREATE] = sys_ep_create,
    [SYS_EP_LOOKUP] = sys_ep_lookup,
    [SYS_IPC_SEND] = sys_ipc_send,
    [SYS_IPC_RECV] = sys_ipc_recv,
    [SYS_IPC_CALL] = sys_ipc_call,
    [SYS_IPC_REPLY] = sys_ipc_reply,
    [SYS_SHM_CREATE] = sys_shm_create,
    [SYS_SHM_MAP] = sys_shm_map,
    [SYS_FB_INFO] = sys_fb_info,
    [SYS_FB_MAP] = sys_fb_map,
    [SYS_INPUT_READ] = sys_input_read,
    [SYS_BLK_INFO] = sys_blk_info,
    [SYS_BLK_READ] = sys_blk_read,
    [SYS_CLOCK_REALTIME] = sys_clock_realtime,
    [SYS_SYSINFO] = sys_sysinfo,
    [SYS_BLK_WRITE] = sys_blk_write,
    [SYS_BLK_FLUSH] = sys_blk_flush,
    [SYS_POWER] = sys_power,
    [SYS_PROC_INFO] = sys_proc_info,
    [SYS_SCHEME_CREATE] = sys_scheme_create,
    [SYS_SCHEME_RECV] = sys_scheme_recv,
    [SYS_SCHEME_REPLY] = sys_scheme_reply,
    [SYS_SCHEME_LIST] = sys_scheme_list,
    [SYS_OPEN] = sys_open,
    [SYS_READ] = sys_read,
    [SYS_WRITE] = sys_write,
    [SYS_SEEK] = sys_seek,
    [SYS_CLOSE] = sys_close,
    [SYS_FSTAT] = sys_fstat,
    [SYS_FSYNC] = sys_fsync,
    [SYS_UNLINK] = sys_unlink,
    [SYS_MKDIR] = sys_mkdir,
    [SYS_RENAME] = sys_rename,
    [SYS_DUP] = sys_dup,
    [SYS_SCHEME_FD] = sys_scheme_fd,
    [SYS_FCALL] = sys_fcall,
    [SYS_FTRUNCATE] = sys_ftruncate,
    [SYS_FS_BASE] = sys_fs_base,
    [SYS_VT] = sys_vt,
    [SYS_SHM_UNMAP] = sys_shm_unmap,
    [SYS_EP_DESTROY] = sys_ep_destroy,
    [SYS_PCI_LIST] = sys_pci_list,
    [SYS_USB_LIST] = sys_usb_list,
    [SYS_PKT_LIST] = sys_pkt_list,
    [SYS_PKT_SEND] = sys_pkt_send,
    [SYS_PKT_RECV] = sys_pkt_recv,
    [SYS_FD_PASS] = sys_fd_pass,
    [SYS_GS_BASE] = sys_gs_base,
    [SYS_SPAWN_CAPS] = sys_spawn_caps,
    [SYS_PCI_CFG] = sys_pci_cfg,
    [SYS_DEV_MAP] = sys_dev_map,
    [SYS_PIO] = sys_pio,
    [SYS_IRQ] = sys_irq,
    [SYS_INPUT_PUSH] = sys_input_push,
    [SYS_PROC_SPAWN] = sys_proc_spawn,
    [SYS_PROC_WAIT] = sys_proc_wait,
    [SYS_PROC_KILL] = sys_proc_kill,
    [SYS_VM_PROTECT] = sys_vm_protect,
    [SYS_SCHED_SET] = sys_sched_set,
    [SYS_SCHED_GET] = sys_sched_get,
    [SYS_DMA_ALLOC] = sys_dma_alloc,
    [SYS_BLK_COUNT] = sys_blk_count,
    [SYS_ACPI_TABLE] = sys_acpi_table,
    [SYS_SHM_PHYS] = sys_shm_phys,
    [SYS_KLOG] = sys_klog,
    [SYS_GETTID] = sys_gettid,
    [SYS_THREAD_CREATE] = sys_thread_create,
    [SYS_THREAD_EXIT] = sys_thread_exit,
    [SYS_FUTEX_WAIT] = sys_futex_wait,
    [SYS_FUTEX_WAKE] = sys_futex_wake,
    [SYS_THREAD_CLEAR_TID] = sys_thread_clear_tid,
    [SYS_FORK] = sys_fork,
    [SYS_EXEC] = sys_exec,
    [SYS_VM_QUERY] = sys_vm_query,
    [SYS_FAULT_ENTRY] = sys_fault_entry,
    [SYS_PREAD] = sys_pread,
    [SYS_PWRITE] = sys_pwrite,
    [SYS_CRED_GET] = sys_cred_get,
    [SYS_CRED_SET] = sys_cred_set,
    [SYS_GETPPID] = sys_getppid,
    [SYS_FOREIGN_ENTRY] = sys_foreign_entry,
    [SYS_BLK_UNLOCK] = sys_blk_unlock,
};
#if defined(__GNUC__)
#pragma GCC diagnostic pop
#endif

void syscall_dispatch(struct trapframe *tf) {
    uint64_t nr = tf->rax;
    if (nr >= SYS_COUNT) {
        if (!foreign_syscall_deliver(tf)) tf->rax = (uint64_t)K_ENOSYS;
        return;
    }
    if (nr == SYS_FAULT_RETURN) {
        if (!fault_return(tf, tf->rdi)) proc_kill_current(-TRAP_PAGE_FAULT - 1);
        return;
    }
    kret_t r = table[nr](tf->rdi, tf->rsi, tf->rdx, tf->r10, tf->r8, tf->r9);
    if (r == K_RETRY) {
        tf->rip -= 2;
        return;
    }
    proc_current()->deadline = 0;
    tf->rax = (uint64_t)r;
}
