#ifndef types_H
#define types_H

#include <stdint.h>

/* --- typy szerokosci bitowej --- */
typedef unsigned char      u8;
typedef unsigned short     u16;
typedef unsigned int       u32;
typedef unsigned long long u64;

typedef signed char        s8;
typedef short              s16;
typedef int                s32;
typedef long long          s64;

typedef __SIZE_TYPE__      size_t;
typedef __PTRDIFF_TYPE__   ptrdiff_t;

#ifndef NULL
#define NULL               ((void *)0)
#endif

#endif /* types_H */