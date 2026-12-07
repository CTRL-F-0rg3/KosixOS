#ifndef KOSIX_PRINTF_H
#define KOSIX_PRINTF_H

#include "printk.h"

#define pr_warm(fmt, ...) printk("[WARN] " fmt "\n", ##__VA_ARGS__)
#define pr_err(fmt, ...)  printk("[ERR]  " fmt "\n", ##__VA_ARGS__)
#define pr_info(fmt, ...) printk("[INFO] " fmt "\n", ##__VA_ARGS__)

#endif /* KOSIX_PRINTF_H */
