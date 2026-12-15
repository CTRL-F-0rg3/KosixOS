#include "console.h"
#include "smp.h"
#include "fbcon.h"
#include "x86.h"
#include "kstring.h"
#include "ksyms.h"
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>

#define COM1 0x3F8

static bool g_ready;

/* Everything printed since boot (kernel and userspace debug output), so
   it can be read back with dmesg and shown when something crashes. */
#define KLOG_SIZE (128 * 1024)
static char g_klog[KLOG_SIZE];
static uint64_t g_klog_pos;

/* While set, vprint formats into this buffer instead of the console. */
static char *g_cap;
static size_t g_cap_len, g_cap_max;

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
  if (g_cap != NULL) {
    if (c != '\r' && g_cap_len + 1 < g_cap_max) g_cap[g_cap_len++] = c;
    return;
  }
  if (c != '\r') g_klog[g_klog_pos++ % KLOG_SIZE] = c;
  fbcon_putc(c);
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
    bool left = false;
    if (*fmt == '-') {
      left = true;
      fmt++;
    }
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
        int n = 0;
        while (s[n]) n++;
        for (int i = n; !left && i < width; i++) put(' ');
        while (*s) put(*s++);
        for (int i = n; left && i < width; i++) put(' ');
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

size_t ksnprintf(char *buf, size_t max, const char *fmt, ...) {
  if (max == 0) return 0;
  uint64_t f = irq_save();
  g_cap = buf;
  g_cap_len = 0;
  g_cap_max = max;
  va_list ap;
  va_start(ap, fmt);
  vprint(fmt, ap);
  va_end(ap);
  size_t n = g_cap_len;
  buf[n] = 0;
  g_cap = NULL;
  irq_restore(f);
  return n;
}

size_t klog_read(char *dst, size_t max) {
  uint64_t f = irq_save();
  uint64_t avail = g_klog_pos < KLOG_SIZE ? g_klog_pos : KLOG_SIZE;
  if (max > avail) max = avail;
  uint64_t start = g_klog_pos - max;
  for (size_t i = 0; i < max; i++) dst[i] = g_klog[(start + i) % KLOG_SIZE];
  irq_restore(f);
  return max;
}

size_t klog_tail(char *dst, size_t max, unsigned lines) {
  if (max == 0) return 0;
  size_t n = klog_read(dst, max - 1);
  size_t start = n;
  unsigned seen = 0;
  /* skip the trailing newline, then walk back over `lines` line breaks */
  if (start > 0 && dst[start - 1] == '\n') start--;
  while (start > 0) {
    if (dst[start - 1] == '\n' && ++seen == lines) break;
    start--;
  }
  /* a cut in the middle of a UTF-8 sequence */
  while (start < n && ((uint8_t)dst[start] & 0xC0) == 0x80) start++;
  memmove(dst, dst + start, n - start);
  dst[n - start] = 0;
  return n - start;
}

static volatile int g_panicking;

void panic_begin(void) {
  __asm__ volatile("cli");
  /* a second CPU (or a fault inside the panic itself) just stops */
  if (__atomic_exchange_n(&g_panicking, 1, __ATOMIC_SEQ_CST)) {
    for (;;) __asm__ volatile("cli; hlt");
  }
  g_cap = NULL;
  smp_halt_others();
  fbcon_panic_screen();
  kprintf("\n================ KERNEL PANIC - jądro KosixOS zatrzymane ================\n");
}

__attribute__((noreturn)) void panic_end(void) {
  kprintf("\nSystem zatrzymany. Zrób zdjęcie całego ekranu i uruchom ponownie (przytrzymaj zasilanie).\n");
  for (;;) __asm__ volatile("cli; hlt");
}

void panic(const char *fmt, ...) {
  panic_begin();
  kprintf("Powód: ");
  va_list ap;
  va_start(ap, fmt);
  vprint(fmt, ap);
  va_end(ap);
  kprintf("\nCPU %u, proces: %s\n", cpu_index(), panic_proc_name());
  backtrace((uint64_t)__builtin_frame_address(0), 0, 0);
  panic_end();
}
