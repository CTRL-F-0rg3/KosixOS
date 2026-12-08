#ifndef KOSIX_CONSOLE_H
#define KOSIX_CONSOLE_H

#include <stddef.h>

void console_init(void);
void console_write(const char *s, size_t len);
void kprintf(const char *fmt, ...);
__attribute__((noreturn)) void panic(const char *fmt, ...);

#endif
