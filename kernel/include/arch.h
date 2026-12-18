#ifndef KOSIX_ARCH_H
#define KOSIX_ARCH_H

#include <stdbool.h>
#include <stdint.h>
#include "trapframe.h"

#define GDT_KCODE 0x08
#define GDT_KDATA 0x10
#define GDT_UDATA (0x18 | 3)
#define GDT_UCODE (0x20 | 3)
#define GDT_TSS 0x28

/* Vector layout: 0-31 exceptions, 32-55 ISA/GSI lines, then kernel vectors. */
#define IRQ_BASE 32
#define IRQ_LINES 24
#define VEC_TIMER 0x40
#define VEC_MSI_BASE 0x50
#define VEC_MSI_COUNT 16
#define VEC_YIELD 0x81
#define VEC_SPURIOUS 0xFF
/* Room for x87/SSE + AVX + AVX-512 in the standard XSAVE layout. */
#define FPU_STATE_MAX 3072

void gdt_init(void);
void gdt_init_cpu(unsigned index);
void idt_init(void);
void idt_load(void);
void syscall_init(void);
void arch_set_kernel_stack(uint64_t top);

/* Legacy 8259 PIC + 8254 PIT (fallback when there is no usable APIC). */
void pic_init(void);
void pic_disable(void);
void pic_unmask(unsigned irq);
void pic_mask(unsigned irq);
void pic_eoi(unsigned irq);
void pit_init(unsigned hz);
bool irq_spurious(unsigned irq);

/* Local APIC + I/O APIC (src/arch/x86_64/apic.c). */
bool apic_init(unsigned hz);
bool apic_active(void);
void apic_eoi(void);
uint32_t apic_id(void);
uint32_t apic_bsp_id(void);
void apic_ap_init(void);
void apic_send_ipi(uint32_t dest, uint8_t vec);
void apic_send_nmi_others(void);
void apic_timer_oneshot(uint64_t ns);
void apic_timer_stop(void);
void apic_timer_periodic(void);

/* Interrupt-controller independent line control, by ISA IRQ number. */
void irq_line_unmask(unsigned irq);
void irq_line_mask(unsigned irq);
void irq_line_eoi(unsigned irq);

/* Timekeeping: tick source plus TSC once it has been calibrated. */
void timer_init(unsigned hz);
uint64_t tsc_read(void);
uint64_t tsc_hz(void);
uint64_t tsc_ns(void);
void udelay(uint64_t us);
void mdelay(uint64_t ms);

uint64_t rtc_unix_time(void);

void fpu_init(void);
void fpu_cpu_init(void);
void fpu_reset(uint8_t *state);
void fpu_save(uint8_t *state);
void fpu_restore(const uint8_t *state);
void fpu_sanitize(uint8_t *state);
uint32_t fpu_state_size(void);

struct trapframe *trap_dispatch(struct trapframe *tf);
void syscall_dispatch(struct trapframe *tf);

#endif
