/* console.c - konsola jadra: serial (COM1) + framebuffer (Limine, UEFI i BIOS) */

#include <stdint.h>
#include "../include/limine.h"

/* ===== serial COM1 (0x3F8) ===== */

#define COM1 0x3F8

static int serial_ready = 0;

static void outb(uint16_t port, uint8_t val) {
    __asm__ volatile ("outb %0, %1" : : "a"(val), "Nd"(port));
}

static uint8_t inb(uint16_t port) {
    uint8_t v;
    __asm__ volatile ("inb %1, %0" : "=a"(v) : "Nd"(port));
    return v;
}

void serial_init(void) {
    outb(COM1 + 1, 0x00);    /* disable interrupts */
    outb(COM1 + 3, 0x80);    /* DLAB on */
    outb(COM1 + 0, 0x01);    /* divisor low: 115200 baud */
    outb(COM1 + 1, 0x00);    /* divisor high */
    outb(COM1 + 3, 0x03);    /* 8N1 */
    outb(COM1 + 2, 0xC7);    /* FIFO on, clear */
    outb(COM1 + 4, 0x0B);    /* RTS/DSR */
    serial_ready = 1;
}

void serial_putc(char c) {
    if (!serial_ready) return;
    if (c == '\n') serial_putc('\r');
    for (;;) {
        if (inb(COM1 + 5) & 0x20) break;   /* transmit empty */
    }
    outb(COM1 + 0, (uint8_t)c);
}

/* ===== framebuffer (Limine) ===== */

__attribute__((used, section(".limine_requests")))
static volatile LIMINE_BASE_REVISION(2);

__attribute__((used, section(".limine_requests")))
static struct limine_framebuffer_request fb_request = {
    .id = LIMINE_FRAMEBUFFER_REQUEST,
    .revision = 0
};

/* font osadzony przez objcopy:
 *   objcopy -O binary --add-section .font_psf=font.psf ...
 * najlatwiej: zaloz plik kernel/src/font.S z incbinem (patrz dol pliku) */
extern char _binary_font_psf_start[];
extern char _binary_font_psf_end[];

static struct limine_framebuffer *g_fb = 0;
static int cx = 0, cy = 0;
static int font_ok = 0;
static int font_h = 16;

#define FONT_W 8
#define TEXT_COL 0xFFFFFF
#define BG_COL   0x000000

static void putpixel(int x, int y, uint32_t color) {
    volatile uint32_t *px =
        (volatile uint32_t *)((uint64_t)g_fb->address + y * (int)g_fb->pitch + x * 4);
    *px = color;
}

static void fb_scroll(void) {
    int fh = font_h;
    int w = (int)g_fb->width;
    int h = (int)g_fb->height;
    if (cy + fh <= h) return;

    uint8_t *base = (uint8_t *)g_fb->address;
    int pitch = (int)g_fb->pitch;
    int move = (h - fh) * pitch;

    for (int i = 0; i < move; i++)
        base[i] = base[i + fh * pitch];

    for (int i = move; i < h * pitch; i++)
        base[i] = 0;

    cy = h - fh;
}

static void font_load(void) {
    /* PSF1: magic 0x36 0x04, mode, charsiz */
    uint8_t *p = (uint8_t *)_binary_font_psf_start;
    if ((uint64_t)(p + 4) > (uint64_t)_binary_font_psf_end) return;
    if (p[0] != 0x36 || p[1] != 0x04) return;
    font_h = p[3];
    if (font_h == 0) font_h = 16;
    font_ok = 1;
}

void console_init(void) {
    serial_init();
    font_load();
    if (fb_request.response == 0 ||
        fb_request.response->framebuffer_count < 1) {
        g_fb = 0;               /* brak FB - zostaje serial */
        return;
    }
    g_fb = fb_request.response->framebuffers[0];
    if (g_fb->bpp != 32) g_fb = 0;   /* tylko 32bpp na razie */
}

void fb_putchar(char c) {
    if (g_fb == 0) return;
    if (c == '\n') {
        cx = 0;
        cy += font_h;
        fb_scroll();
        return;
    }
    if (!font_ok) {
        /* awaryjnie: kwadracik 6x8 na znak */
        for (int y = 0; y < 8; y++)
            for (int x = 0; x < 6; x++)
                putpixel(cx + x, cy + y, ((x + y) & 1) ? TEXT_COL : BG_COL);
        cx += 8;
        if (cx + 8 > (int)g_fb->width) { cx = 0; cy += 8; fb_scroll(); }
        return;
    }
    uint8_t *glyph =
        (uint8_t *)_binary_font_psf_start + 4 + (unsigned char)c * font_h;
    for (int row = 0; row < font_h; row++) {
        for (int col = 0; col < FONT_W; col++) {
            if (glyph[row] & (1 << (7 - col)))
                putpixel(cx + col, cy + row, TEXT_COL);
        }
    }
    cx += FONT_W;
    if (cx + FONT_W > (int)g_fb->width) {
        cx = 0;
        cy += font_h;
        fb_scroll();
    }
}

void fb_clear(void) {
    if (g_fb == 0) return;
    uint8_t *base = (uint8_t *)g_fb->address;
    for (int i = 0; i < (int)g_fb->pitch * (int)g_fb->height; i++)
        base[i] = 0;
    cx = 0;
    cy = 0;
}

/* ===== wspolny interfejs dla printk.h ===== */

void emit(char c) {
    serial_putc(c);
    fb_putchar(c);
}

void console_puts(const char *s) {
    while (*s) emit(*s++);
}