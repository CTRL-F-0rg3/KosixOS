#include "console.h"
#include "x86.h"
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>

#define COM1 0x3F8

static bool g_ready;

void console_init(void) {
  outb(COM1 + 1, 0x00);
  outb(COM1 + 3, 0x80);
  outb(COM1 + 0, 0x01);
  outb(COM1 + 1, 0x00);
  outb(COM1 + 3, 0x03);
  outb(COM1 + 2, 0xC7);
  outb(COM1 + 4, 0x0B);
  g_ready = true;
}

static void put(char c) {
  if (!g_ready) return;
  for (int i = 0; i < 100000 && (inb(COM1 + 5) & 0x20) == 0; i++) cpu_relax();
  outb(COM1, (uint8_t)c);
}

void console_write(const char *s, size_t len) {
  for (size_t i = 0; i < len; i++) {
    if (s[i] == '\n') put('\r');
    put(s[i]);
  }
}

static void put_num(uint64_t v, unsigned base, int width, char pad, bool neg) {
  char buf[24];
  int n = 0;
  do {
    unsigned d = (unsigned)(v % base);
    buf[n++] = (char)(d < 10 ? '0' + d : 'a' + d - 10);
    v /= base;
  } while (v != 0);
  if (neg) buf[n++] = '-';
  while (n < width) buf[n++] = pad;
  while (n > 0) put(buf[--n]);
}

static void vprint(const char *fmt, va_list ap) {
  for (; *fmt; fmt++) {
    if (*fmt != '%') {
      if (*fmt == '\n') put('\r');
      put(*fmt);
      continue;
    }
    fmt++;
    char pad = ' ';
    int width = 0;
    if (*fmt == '0') {
      pad = '0';
      fmt++;
    }
    while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
    bool lng = false;
    while (*fmt == 'l') {
      lng = true;
      fmt++;
    }
    switch (*fmt) {
      case 'd': {
        int64_t v = lng ? va_arg(ap, int64_t) : va_arg(ap, int);
        put_num(v < 0 ? (uint64_t)-v : (uint64_t)v, 10, width, pad, v < 0);
        break;
      }
      case 'u':
        put_num(lng ? va_arg(ap, uint64_t) : va_arg(ap, unsigned), 10, width, pad, false);
        break;
      case 'x':
        put_num(lng ? va_arg(ap, uint64_t) : va_arg(ap, unsigned), 16, width, pad, false);
        break;
      case 'p':
        put('0');
        put('x');
        put_num((uint64_t)va_arg(ap, void *), 16, 16, '0', false);
        break;
      case 's': {
        const char *s = va_arg(ap, const char *);
        if (s == 0) s = "(null)";
        while (*s) put(*s++);
        break;
      }
      case 'c':
        put((char)va_arg(ap, int));
        break;
      case '%':
        put('%');
        break;
      default:
        put('%');
        put(*fmt);
        break;
    }
  }
}

void kprintf(const char *fmt, ...) {
  uint64_t f = irq_save();
  va_list ap;
  va_start(ap, fmt);
  vprint(fmt, ap);
  va_end(ap);
  irq_restore(f);
}

void panic(const char *fmt, ...) {
  __asm__ volatile("cli");
  kprintf("\n[panic] ");
  va_list ap;
  va_start(ap, fmt);
  vprint(fmt, ap);
  va_end(ap);
  kprintf("\n");
  for (;;) __asm__ volatile("cli; hlt");
}
