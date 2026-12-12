struct object;

void __register_frame_info(const void *begin, struct object *object)
{
	(void)begin;
	(void)object;
}

void *__deregister_frame_info(const void *begin)
{
	(void)begin;
	return 0;
}

int __popcountdi2(unsigned long value)
{
	value = value - ((value >> 1) & 0x5555555555555555UL);
	value = (value & 0x3333333333333333UL) + ((value >> 2) & 0x3333333333333333UL);
	value = (value + (value >> 4)) & 0x0f0f0f0f0f0f0f0fUL;
	return (int)((value * 0x0101010101010101UL) >> 56);
}

typedef unsigned __int128 u128;
typedef __int128 i128;

static int leading_zeros(u128 value)
{
	unsigned long high = (unsigned long)(value >> 64);
	if (high)
		return __builtin_clzl(high);
	return 64 + __builtin_clzl((unsigned long)value);
}

u128 __udivmodti4(u128 dividend, u128 divisor, u128 *remainder)
{
	if (divisor == 0)
		__builtin_trap();
	if (divisor > dividend) {
		if (remainder)
			*remainder = dividend;
		return 0;
	}
	if ((dividend >> 64) == 0) {
		unsigned long a = (unsigned long)dividend, b = (unsigned long)divisor;
		if (remainder)
			*remainder = a % b;
		return a / b;
	}
	int shift = leading_zeros(divisor) - leading_zeros(dividend);
	u128 quotient = 0;
	divisor <<= shift;
	for (; shift >= 0; shift--) {
		quotient <<= 1;
		if (dividend >= divisor) {
			dividend -= divisor;
			quotient |= 1;
		}
		divisor >>= 1;
	}
	if (remainder)
		*remainder = dividend;
	return quotient;
}

u128 __udivti3(u128 a, u128 b)
{
	return __udivmodti4(a, b, 0);
}

u128 __umodti3(u128 a, u128 b)
{
	u128 r;
	__udivmodti4(a, b, &r);
	return r;
}

static u128 magnitude(i128 value)
{
	return value < 0 ? -(u128)value : (u128)value;
}

i128 __divmodti4(i128 a, i128 b, i128 *remainder)
{
	u128 r;
	u128 q = __udivmodti4(magnitude(a), magnitude(b), &r);
	if (remainder)
		*remainder = a < 0 ? -(i128)r : (i128)r;
	return (a < 0) != (b < 0) ? -(i128)q : (i128)q;
}

i128 __divti3(i128 a, i128 b)
{
	return __divmodti4(a, b, 0);
}

i128 __modti3(i128 a, i128 b)
{
	i128 r;
	__divmodti4(a, b, &r);
	return r;
}
