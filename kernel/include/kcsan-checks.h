#ifndef KOSIX_KCSAN_CHECKS_H
#define KOSIX_KCSAN_CHECKS_H

#define kcsan_check_access(p, size, type) ((void)(p), (void)(size), (void)(type))
#define ASSERT_EXCLUSIVE_WRITER(var) ((void)&(var))

#endif
