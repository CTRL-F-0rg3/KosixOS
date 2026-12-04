#include "syscall_nr.h"
#include "kerr.h"
#include "trapframe.h"

typedef kret_t (*sys_fn)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);

static kret_t sys_nosys(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    (void)a; (void)b; (void)c; (void)d; (void)e; (void)f;
    return K_ENOSYS;
}

extern kret_t sys_exit(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
extern kret_t sys_yield(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
extern kret_t sys_debug_write(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
extern kret_t sys_vm_map(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);

#if defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Woverride-init"
#endif
static sys_fn table[SYS_COUNT] = {
    [0 ... SYS_COUNT - 1] = sys_nosys,
    [SYS_EXIT] = sys_exit,
    [SYS_YIELD] = sys_yield,
    [SYS_DEBUG_WRITE] = sys_debug_write,
    [SYS_VM_MAP] = sys_vm_map,
};
#if defined(__GNUC__)
#pragma GCC diagnostic pop
#endif

void syscall_dispatch(struct trapframe *tf) {
    uint64_t nr = tf->rax;
    if (nr >= SYS_COUNT) {
        tf->rax = (uint64_t)K_ENOSYS;
        return;
    }
    tf->rax = (uint64_t)table[nr](tf->rdi, tf->rsi, tf->rdx, tf->r10, tf->r8, tf->r9);
}
