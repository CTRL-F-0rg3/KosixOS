#define _GNU_SOURCE
#include <errno.h>
#include <signal.h>
#include <stddef.h>
#include <string.h>
#include <ucontext.h>
#include "ksigaction.h"
#include "lock.h"
#include "kosix_impl.h"

struct kosix_fault {
	uint64_t r15, r14, r13, r12, r11, r10, r9, r8;
	uint64_t rbp, rdi, rsi, rdx, rcx, rbx, rax;
	uint64_t rip, rflags, rsp;
	uint64_t vec, err, addr, reserved;
	unsigned char fpu[512];
};

enum {
	VEC_DIVIDE = 0,
	VEC_BREAKPOINT = 3,
	VEC_INVALID_OPCODE = 6,
	VEC_GENERAL_PROTECTION = 13,
	VEC_PAGE_FAULT = 14,
	VEC_ALIGNMENT = 17,
};

static struct k_sigaction g_actions[_NSIG];
static volatile int g_lock[1];
static int g_entry_set;

static int is_fault_signal(int sig)
{
	return sig == SIGSEGV || sig == SIGBUS || sig == SIGILL || sig == SIGFPE || sig == SIGTRAP;
}

static int has_handler(const struct k_sigaction *a)
{
	return a->handler != SIG_DFL && a->handler != SIG_IGN;
}

void __kosix_fault(struct kosix_fault *f);

/* sigaltstack per thread, by kernel thread id */
#define ALTSTACKS 256

static struct {
	long tid;
	stack_t stack;
} g_altstacks[ALTSTACKS];
static volatile int g_alt_lock[1];

static stack_t *altstack_of(long tid, int create)
{
	stack_t *found = 0;
	LOCK(g_alt_lock);
	for (int i = 0; i < ALTSTACKS && !found; i++)
		if (g_altstacks[i].tid == tid) found = &g_altstacks[i].stack;
	for (int i = 0; i < ALTSTACKS && !found && create; i++) {
		if (g_altstacks[i].tid == 0) {
			g_altstacks[i].tid = tid;
			g_altstacks[i].stack = (stack_t){.ss_flags = SS_DISABLE};
			found = &g_altstacks[i].stack;
		}
	}
	UNLOCK(g_alt_lock);
	return found;
}

static int on_stack(const stack_t *s, uintptr_t sp)
{
	return sp > (uintptr_t)s->ss_sp && sp <= (uintptr_t)s->ss_sp + s->ss_size;
}

long __kosix_sigaltstack(const stack_t *ss, stack_t *old)
{
	long tid = KS0(K_GETTID);
	stack_t *cur = altstack_of(tid, ss != 0);
	uintptr_t sp = (uintptr_t)__builtin_frame_address(0);
	if (old) {
		*old = cur ? *cur : (stack_t){.ss_flags = SS_DISABLE};
		if (cur && !(cur->ss_flags & SS_DISABLE) && on_stack(cur, sp)) old->ss_flags |= SS_ONSTACK;
	}
	if (ss) {
		if (!cur) return -ENOMEM;
		if (!(cur->ss_flags & SS_DISABLE) && on_stack(cur, sp)) return -EPERM;
		if (!(ss->ss_flags & SS_DISABLE) && ss->ss_size < MINSIGSTKSZ) return -ENOMEM;
		*cur = *ss;
		cur->ss_flags &= SS_DISABLE;
	}
	return 0;
}

/* Calls fn(arg) with the stack pointer at `top` (16-byte aligned). */
void __kosix_on_stack(void *arg, void (*fn)(void *), void *top);
__asm__(".text\n"
	".global __kosix_on_stack\n"
	".hidden __kosix_on_stack\n"
	".type __kosix_on_stack,@function\n"
	"__kosix_on_stack:\n"
	"	push %rbp\n"
	"	mov %rsp, %rbp\n"
	"	and $-16, %rdx\n"
	"	mov %rdx, %rsp\n"
	"	call *%rsi\n"
	"	mov %rbp, %rsp\n"
	"	pop %rbp\n"
	"	ret\n");
long __kosix_syscall(long, long, long, long, long, long, long);

long __kosix_sigaction(int sig, const struct k_sigaction *act, struct k_sigaction *old)
{
	if (sig < 1 || sig >= _NSIG) return -EINVAL;
	LOCK(g_lock);
	if (old) *old = g_actions[sig];
	if (act) g_actions[sig] = *act;
	int register_entry = act && is_fault_signal(sig) && has_handler(act) && !g_entry_set;
	if (register_entry) g_entry_set = 1;
	UNLOCK(g_lock);
	if (register_entry) KS1(K_FAULT_ENTRY, __kosix_fault);
	return 0;
}

static int signal_for(const struct kosix_fault *f, int *code)
{
	switch (f->vec) {
	case VEC_PAGE_FAULT:
		*code = f->err & 1 ? SEGV_ACCERR : SEGV_MAPERR;
		return SIGSEGV;
	case VEC_GENERAL_PROTECTION:
		*code = SI_KERNEL;
		return SIGSEGV;
	case VEC_INVALID_OPCODE:
		*code = ILL_ILLOPN;
		return SIGILL;
	case VEC_BREAKPOINT:
		*code = SI_KERNEL;
		return SIGTRAP;
	case VEC_ALIGNMENT:
		*code = BUS_ADRALN;
		return SIGBUS;
	case VEC_DIVIDE:
		*code = FPE_INTDIV;
		return SIGFPE;
	default:
		*code = 0;
		return SIGFPE;
	}
}

static void to_context(mcontext_t *m, const struct kosix_fault *f)
{
	greg_t *g = m->gregs;
	g[REG_R8] = f->r8, g[REG_R9] = f->r9, g[REG_R10] = f->r10, g[REG_R11] = f->r11;
	g[REG_R12] = f->r12, g[REG_R13] = f->r13, g[REG_R14] = f->r14, g[REG_R15] = f->r15;
	g[REG_RDI] = f->rdi, g[REG_RSI] = f->rsi, g[REG_RBP] = f->rbp, g[REG_RBX] = f->rbx;
	g[REG_RDX] = f->rdx, g[REG_RAX] = f->rax, g[REG_RCX] = f->rcx, g[REG_RSP] = f->rsp;
	g[REG_RIP] = f->rip, g[REG_EFL] = f->rflags, g[REG_CSGSFS] = 0x33;
	g[REG_ERR] = f->err, g[REG_TRAPNO] = f->vec, g[REG_CR2] = f->addr;
	m->fpregs = (struct _fpstate *)f->fpu;
}

static void from_context(struct kosix_fault *f, const mcontext_t *m)
{
	const greg_t *g = m->gregs;
	f->r8 = g[REG_R8], f->r9 = g[REG_R9], f->r10 = g[REG_R10], f->r11 = g[REG_R11];
	f->r12 = g[REG_R12], f->r13 = g[REG_R13], f->r14 = g[REG_R14], f->r15 = g[REG_R15];
	f->rdi = g[REG_RDI], f->rsi = g[REG_RSI], f->rbp = g[REG_RBP], f->rbx = g[REG_RBX];
	f->rdx = g[REG_RDX], f->rax = g[REG_RAX], f->rcx = g[REG_RCX], f->rsp = g[REG_RSP];
	f->rip = g[REG_RIP], f->rflags = g[REG_EFL];
	if (m->fpregs && (void *)m->fpregs != f->fpu) memcpy(f->fpu, m->fpregs, sizeof f->fpu);
}

/* Entered by the kernel when the program makes a Linux system call directly
   (the `syscall` instruction with a Linux number, as Rust's rustix does)
   instead of through libc: run it through the same emulation. */
void __kosix_foreign_syscall(struct kosix_fault *f)
{
	f->rax = __kosix_syscall(f->rax, f->rdi, f->rsi, f->rdx, f->r10, f->r8, f->r9);
	for (;;) KS1(K_FAULT_RETURN, f);
}

/* Entered by the kernel on the faulting thread's stack. Without a handler
   the fault entry is dropped, so returning faults again and the kernel ends
   the process with its usual crash report. */
struct delivery {
	struct kosix_fault *f;
	struct k_sigaction action;
	int sig, code;
	stack_t stack;
};

static void deliver(void *arg)
{
	struct delivery *d = arg;
	siginfo_t info = {.si_signo = d->sig, .si_code = d->code};
	info.si_addr = (void *)d->f->addr;
	ucontext_t context = {0};
	context.uc_stack = d->stack;
	to_context(&context.uc_mcontext, d->f);
	if (d->action.flags & SA_SIGINFO)
		((void (*)(int, siginfo_t *, void *))d->action.handler)(d->sig, &info, &context);
	else
		d->action.handler(d->sig);
	from_context(d->f, &context.uc_mcontext);
}

void __kosix_fault(struct kosix_fault *f)
{
	struct delivery d = {.f = f};
	d.sig = signal_for(f, &d.code);
	d.action = g_actions[d.sig];
	if (!has_handler(&d.action)) {
		KS1(K_FAULT_ENTRY, 0);
		for (;;) KS1(K_FAULT_RETURN, f);
	}
	if (d.action.flags & SA_RESETHAND) g_actions[d.sig].handler = SIG_DFL;
	stack_t *alt = (d.action.flags & SA_ONSTACK) ? altstack_of(KS0(K_GETTID), 0) : 0;
	if (alt && !(alt->ss_flags & SS_DISABLE) && !on_stack(alt, f->rsp)) {
		d.stack = *alt;
		d.stack.ss_flags = SS_ONSTACK;
		__kosix_on_stack(&d, deliver, (char *)alt->ss_sp + alt->ss_size);
	} else {
		d.stack = (stack_t){.ss_flags = SS_DISABLE};
		deliver(&d);
	}
	for (;;) KS1(K_FAULT_RETURN, f);
}
