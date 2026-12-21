#include "fault.h"
#include "arch.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "proc.h"

#define RED_ZONE 128
#define FLAG_TRAP 0x100ULL
#define FLAG_DIRECTION 0x400ULL
#define USER_FLAGS 0xCD5ULL
/* The whole XSAVE image (AVX, AVX-512) follows the frame on the stack; the
   frame itself keeps the 512-byte legacy area the libc knows about. */
#define XSTATE_OFFSET ((sizeof(struct fault_frame) + 63) & ~63ULL)

static bool deliverable(uint64_t vec) {
  switch (vec) {
    case 0:  /* divide error */
    case 3:  /* breakpoint */
    case 4:  /* overflow */
    case 5:  /* bound range */
    case 6:  /* invalid opcode */
    case 13: /* general protection */
    case 14: /* page fault */
    case 16: /* x87 fault */
    case 17: /* alignment check */
    case 19: /* SIMD fault */
      return true;
    default:
      return false;
  }
}

static void save_registers(struct fault_frame *f, const struct trapframe *tf) {
  *f = (struct fault_frame){
      .r15 = tf->r15, .r14 = tf->r14, .r13 = tf->r13, .r12 = tf->r12,
      .r11 = tf->r11, .r10 = tf->r10, .r9 = tf->r9, .r8 = tf->r8,
      .rbp = tf->rbp, .rdi = tf->rdi, .rsi = tf->rsi, .rdx = tf->rdx,
      .rcx = tf->rcx, .rbx = tf->rbx, .rax = tf->rax,
      .rip = tf->rip, .rflags = tf->rflags, .rsp = tf->rsp,
      .vec = tf->vec, .err = tf->err,
  };
}

static void load_registers(struct trapframe *tf, const struct fault_frame *f) {
  tf->r15 = f->r15, tf->r14 = f->r14, tf->r13 = f->r13, tf->r12 = f->r12;
  tf->r11 = f->r11, tf->r10 = f->r10, tf->r9 = f->r9, tf->r8 = f->r8;
  tf->rbp = f->rbp, tf->rdi = f->rdi, tf->rsi = f->rsi, tf->rdx = f->rdx;
  tf->rcx = f->rcx, tf->rbx = f->rbx, tf->rax = f->rax;
  tf->rip = f->rip;
  tf->rsp = f->rsp;
  tf->rflags = (f->rflags & USER_FLAGS) | 0x202;
}

/* The frame goes below the red zone of the interrupted code; `entry` is
   called with it as its only argument and a null return address, so it can
   only leave through fault_return. */
static bool deliver(struct trapframe *tf, uint64_t entry, uint64_t addr) {
  proc_t *p = proc_current();
  struct fault_frame f;
  save_registers(&f, tf);
  f.addr = addr;
  fpu_save(p->fpu);
  memcpy(f.fpu, p->fpu, sizeof(f.fpu));
  uint32_t xstate = fpu_state_size() > sizeof(f.fpu) ? fpu_state_size() : 0;
  uint64_t at = (tf->rsp - RED_ZONE - XSTATE_OFFSET - xstate) & ~63ULL;
  uint64_t no_return = 0;
  if (!vmm_copy(p->space, at, &f, sizeof(f), true)) return false;
  if (xstate && !vmm_copy(p->space, at + XSTATE_OFFSET, p->fpu, xstate, true)) return false;
  if (!vmm_copy(p->space, at - 8, &no_return, 8, true)) return false;
  tf->rip = entry;
  tf->rsp = at - 8;
  tf->rdi = at;
  tf->rflags &= ~(FLAG_TRAP | FLAG_DIRECTION);
  return true;
}

bool fault_deliver(struct trapframe *tf, uint64_t addr) {
  uint64_t entry = proc_current()->group->fault_entry;
  return entry != 0 && deliverable(tf->vec) && deliver(tf, entry, addr);
}

/* A syscall number the kernel does not know is a raw Linux system call
   (Rust's rustix makes them directly). The libc emulates it in userspace:
   the frame carries the number in rax and the arguments in rdi, rsi, rdx,
   r10, r8, r9, and the result goes back in rax. */
bool foreign_syscall_deliver(struct trapframe *tf) {
  uint64_t entry = proc_current()->group->foreign_entry;
  return entry != 0 && deliver(tf, entry, 0);
}

bool fault_return(struct trapframe *tf, uint64_t frame) {
  proc_t *p = proc_current();
  struct fault_frame f;
  if (!vmm_copy(p->space, frame, &f, sizeof(f), false)) return false;
  if (f.rip >= USER_SPACE_END || f.rsp >= USER_SPACE_END) return false;
  uint32_t xstate = fpu_state_size() > sizeof(f.fpu) ? fpu_state_size() : 0;
  if (xstate && !vmm_copy(p->space, frame + XSTATE_OFFSET, p->fpu, xstate, false)) return false;
  load_registers(tf, &f);
  memcpy(p->fpu, f.fpu, sizeof(f.fpu));
  fpu_sanitize(p->fpu);
  fpu_restore(p->fpu);
  return true;
}
