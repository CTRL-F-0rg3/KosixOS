#ifndef KOSIX_PRINTK_H
#define KOSIX_PRINTK_H

#include "console.h"

#define printk(...) kprintf(__VA_ARGS__)
#define KERN_INFO ""
#define KERN_WARNING "[warn] "
#define KERN_ERR "[err] "

#endif
