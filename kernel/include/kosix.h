#ifndef KOSIX_KOSIX_H
#define KOSIX_KOSIX_H

/* Common kernel umbrella header. */
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "compiler.h"
#include "console.h"
#include "kstring.h"
#include "support.h"

#include "version.h"

#define ALIGN_UP_POW2(v, a) (((v) + ((a) - 1)) & ~((__typeof__(v))(a) - 1))
#define ALIGN_DOWN_POW2(v, a) ((v) & ~((__typeof__(v))(a) - 1))
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))

#endif
