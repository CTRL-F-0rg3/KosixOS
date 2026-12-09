#ifndef KOSIX_ARCH_H
#define KOSIX_ARCH_H

#include <stdint.h>
#include "trapframe.h"

#define GDT_KCODE 0x08
#define GDT_KDATA 0x10
#define GDT_UDATA (0x18 | 3)
#define GDT_UCODE (0x20 | 3)
#define GDT_TSS 0x28

#define IRQ_BASE 32
#define FPU_STATE_SIZE 512

void gdt_init(void);
void idt_init(void);
void syscall_init(void);
void arch_set_kernel_stack(uint64_t top);

void pic_init(void);
void pic_unmask(unsigned irq);
void pic_mask(unsigned irq);
void pic_eoi(unsigned irq);
void pit_init(unsigned hz);

uint64_t rtc_unix_time(void);

void fpu_init(void);
void fpu_reset(uint8_t *state);
void fpu_save(uint8_t *state);
void fpu_restore(const uint8_t *state);

struct trapframe *trap_dispatch(struct trapframe *tf);
void syscall_dispatch(struct trapframe *tf);

#endif
