#ifndef KOSIX_ARGS_H
#define KOSIX_ARGS_H

#include <stdarg.h>

#define KARGS_MAX 16

struct kargs {
  int argc;
  const char *argv[KARGS_MAX];
};

#endif
