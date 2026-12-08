long __kosix_syscall(long, long, long, long, long, long, long);

long __syscall_cp_asm(volatile int *cancel, long n, long a, long b, long c, long d, long e, long f)
{
	(void)cancel;
	return __kosix_syscall(n, a, b, c, d, e, f);
}
