#include "elf.h"
#include "userspace.h"
#include "jump.h"

extern uintptr_t hhdm_offset;
extern uintptr_t pmm_alloc_page(void);
extern int vmm_map_user(uintptr_t va, uintptr_t pa, uint32_t flags);

#define VMM_READ  (1u << 0)
#define VMM_WRITE (1u << 1)
#define VMM_EXEC  (1u << 2)
#define VMM_USER  (1u << 3)

int enter_userspace_elf(const void *image, size_t size) {
  uintptr_t entry;
  if (elf_load(image, size, &entry) != 0) return -1;
  enter_userspace(entry, 0);
}

static uintptr_t alloc_kernel_stack(void) {
    uintptr_t base = 0;
    uintptr_t top = 0;
    for (size_t i = 0; i < KERNEL_STACK_PAGES; i++) {
        uintptr_t pa = pmm_alloc_page();
        if (i == 0) base = pa;
        top = pa + 4096;
    }
    (void)base;
    return top + hhdm_offset;
}

static void map_user_stack(void) {
    for (size_t i = 0; i < USER_STACK_PAGES; i++) {
        uintptr_t va = USER_STACK_TOP - (i + 1) * 4096;
        vmm_map_user(va, pmm_alloc_page(), VMM_USER | VMM_READ | VMM_WRITE);
    }
}

__attribute__((noreturn)) void enter_userspace(uintptr_t entry, uintptr_t arg) {
    map_user_stack();

    jump_ctx_t ctx = {
        .entry     = entry,
        .user_sp   = USER_STACK_TOP,
        .kernel_sp = alloc_kernel_stack(),
        .arg       = arg,
    };

    jump_to_user(&ctx);
}
