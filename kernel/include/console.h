#ifndef KOSIX_CONSOLE_H
#define KOSIX_CONSOLE_H

#include <stddef.h>

void console_init(void);
void console_write(const char *s, size_t len);
void kprintf(const char *fmt, ...);
__attribute__((noreturn)) void panic(const char *fmt, ...);
/* Formats into buf (always NUL-terminated); returns the length. */
size_t ksnprintf(char *buf, size_t max, const char *fmt, ...);
/* The newest `max` bytes of the log. */
size_t klog_read(char *dst, size_t max);
/* The last `lines` lines of the log, NUL-terminated. */
size_t klog_tail(char *dst, size_t max, unsigned lines);
/* Panic screen for callers that print their own report in between. */
void panic_begin(void);
__attribute__((noreturn)) void panic_end(void);
const char *panic_proc_name(void);

#endif
