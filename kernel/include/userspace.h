#ifndef USERSPACE_H
#define USERSPACE_H

#include <stdint.h>
#include <stddef.h>

#define USER_STACK_TOP    0x00007FFFFFFFF000UL
#define USER_STACK_PAGES  16
#define KERNEL_STACK_PAGES 4

__attribute__((noreturn)) void enter_userspace(uintptr_t entry, uintptr_t arg);
int enter_userspace_elf(const void *image, size_t size);

#endif
