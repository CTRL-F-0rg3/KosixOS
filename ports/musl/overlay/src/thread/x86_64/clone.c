#define _GNU_SOURCE
#include <errno.h>
#include <sched.h>
#include <stdarg.h>
#include <stdint.h>
#include "../../kosix/kosix_impl.h"

void __kosix_thread_entry(void);

__asm__(
	".text\n"
	".global __kosix_thread_entry\n"
	".type __kosix_thread_entry, @function\n"
	"__kosix_thread_entry:\n"
	"	xor %ebp, %ebp\n"
	"	pop %rax\n"
	"	pop %rdi\n"
	"	call *%rax\n"
	"	mov %eax, %edi\n"
	"	mov $14, %eax\n"
	"	syscall\n"
	"	ud2\n");

int __clone(int (*func)(void *), void *stack, int flags, void *arg, ...)
{
	va_list ap;
	va_start(ap, arg);
	int *parent_tid = va_arg(ap, int *);
	void *tls = va_arg(ap, void *);
	int *child_tid = va_arg(ap, int *);
	va_end(ap);

	if (!(flags & CLONE_VM)) return -ENOSYS;

	void **sp = (void **)((uintptr_t)stack & -16UL) - 2;
	sp[0] = (void *)func;
	sp[1] = arg;

	long tid = KS5(K_THREAD_CREATE, __kosix_thread_entry, sp,
		(flags & CLONE_SETTLS) ? tls : 0,
		(flags & CLONE_PARENT_SETTID) ? parent_tid : 0,
		(flags & CLONE_CHILD_CLEARTID) ? child_tid : 0);
	return tid < 0 ? -EAGAIN : tid;
}
