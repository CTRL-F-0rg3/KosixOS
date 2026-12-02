#ifndef KERR_H
#define KERR_H

#include <stdint.h>

enum kerr {
    K_OK = 0,
    K_EINVAL = -1,
    K_ENOSYS = -2,
    K_ENOMEM = -3,
    K_EPERM = -4,
    K_EBADCAP = -5,
    K_EAGAIN = -6,
    K_EDEAD = -7,
    K_EFAULT = -8,
    K_ETIMEDOUT = -9,
    K_EEXIST = -10,
    K_E2BIG = -11
};

typedef int64_t kret_t;

#endif
