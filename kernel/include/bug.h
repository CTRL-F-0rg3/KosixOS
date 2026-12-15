#ifndef KOSIX_BUG_H
#define KOSIX_BUG_H

#include "console.h"

#define BUG() panic("BUG at %s:%d", __FILE__, __LINE__)
#define BUG_ON(c) do { if (__builtin_expect(!!(c), 0)) BUG(); } while (0)
#define WARN_ON(c) ({ int __w = !!(c); if (__w) kprintf("[warn] %s:%d: %s\n", __FILE__, __LINE__, #c); __w; })
#define WARN_ON_ONCE(c) ({ static int __once; int __w = !!(c); if (__w && !__once) { __once = 1; kprintf("[warn] %s:%d: %s\n", __FILE__, __LINE__, #c); } __w; })

#endif
