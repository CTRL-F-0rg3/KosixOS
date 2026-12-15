long __kosix_syscall(long, long, long, long, long, long, long);

long __syscall_cp_asm(volatile int *cancel, long n, long a, long b, long c, long d, long e, long f)
{
	(void)cancel;
	return __kosix_syscall(n, a, b, c, d, e, f);
}

__asm__(
	".text\n"
	".global __cp_begin\n.hidden __cp_begin\n"
	".global __cp_end\n.hidden __cp_end\n"
	".global __cp_cancel\n.hidden __cp_cancel\n"
	"__cp_begin:\n"
	"__cp_end:\n"
	"__cp_cancel:\n"
	"	jmp __cancel\n");
