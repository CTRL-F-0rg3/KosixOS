#include "jump.h"


#if defined(__x86_64__)


#ifndef JUMP_USER_DS
#define JUMP_USER_DS (0x18 | 3)
#endif
#ifndef JUMP_USER_CS
#define JUMP_USER_CS (0x20 | 3)
#endif


extern void tss_set_rsp0(uint64_t rsp0);

void jump_set_kernel_stack(uintptr_t top) {
    tss_set_rsp0(top);
}

__attribute__((noreturn)) void jump_to_user(const jump_ctx_t *ctx) {
    jump_set_kernel_stack(ctx->kernel_sp);

    asm volatile(
        "cli\n"
        "pushq %[ss]\n"
        "pushq %[usp]\n"
        "pushq $0x202\n"            /* RFLAGS: IF=1, bit 1 always 1 */
        "pushq %[cs]\n"
        "pushq %[rip]\n"
        "iretq\n"
        :
        : [ss]  "i"(JUMP_USER_DS),
          [cs]  "i"(JUMP_USER_CS),
          [usp] "r"(ctx->user_sp),
          [rip] "r"(ctx->entry),
          "D"(ctx->arg)             /* rdi */
        : "memory");
    __builtin_unreachable();
}

/* jmp . */
const uint8_t jump_test_code[] = { 0xEB, 0xFE };

/*  arm64  */
#elif defined(__aarch64__)

void jump_set_kernel_stack(uintptr_t top) {
  (void)top;
}

__attribute__((noreturn)) void jump_to_user(const jump_ctx_t *ctx) {
    asm volatile(
        "msr  daifset, #0xf\n"
        "msr  sp_el0, %[usp]\n"
        "msr  elr_el1, %[pc]\n"
        "msr  spsr_el1, xzr\n"       /* EL0t, */
        "mov  x0, %[arg]\n"
        "mov  sp, %[ksp]\n"          /* */
        "isb\n"
        "eret\n"
        :
        : [usp] "r"(ctx->user_sp),
          [pc]  "r"(ctx->entry),
          [arg] "r"(ctx->arg),
          [ksp] "r"(ctx->kernel_sp)
        : "x0", "memory");
    __builtin_unreachable();
}

/* b . */
const uint8_t jump_test_code[] = { 0x00, 0x00, 0x00, 0x14 };

/*  riscv64 */
#elif defined(__riscv) && (__riscv_xlen == 64)

#define SSTATUS_SIE  (1UL << 1)
#define SSTATUS_SPIE (1UL << 5)
#define SSTATUS_SPP  (1UL << 8)
#define SSTATUS_SUM  (1UL << 18)

static inline uint64_t csr_read_sstatus(void) {
    uint64_t v; asm volatile("csrr %0, sstatus" : "=r"(v)); return v;
}
static inline void csr_write_sstatus(uint64_t v) {
    asm volatile("csrw sstatus, %0" :: "r"(v));
}

void jump_set_kernel_stack(uintptr_t top) {
  asm volatile("csrw sscratch, %0" :: "r"(top));
}

__attribute__((noreturn)) void jump_to_user(const jump_ctx_t *ctx) {
    uint64_t s = csr_read_sstatus();
    s &= ~(SSTATUS_SPP | SSTATUS_SIE);  
    s |=  SSTATUS_SPIE;                
    csr_write_sstatus(s);

    jump_set_kernel_stack(ctx->kernel_sp);

    asm volatile(
        "csrw sepc, %[pc]\n"
        "mv   a0, %[arg]\n"
        "mv   sp, %[usp]\n"
        "sret\n"
        :
        : [pc]  "r"(ctx->entry),
          [arg] "r"(ctx->arg),
          [usp] "r"(ctx->user_sp)
        : "a0", "memory");
    __builtin_unreachable();
}

/* j . */
const uint8_t jump_test_code[] = { 0x6F, 0x00, 0x00, 0x00 };

#else
#error "jump.c: nieobsługiwana architektura"
#endif

const size_t jump_test_code_size = sizeof(jump_test_code);
