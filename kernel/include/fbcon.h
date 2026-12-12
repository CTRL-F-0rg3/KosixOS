#ifndef KOSIX_FBCON_H
#define KOSIX_FBCON_H

#include <stdbool.h>
#include <stdint.h>

/* Kernel log on the boot framebuffer: laptops have no serial port, so this
   is the only place early messages and panics can be seen. */
void fbcon_init(volatile uint32_t *fb, uint64_t width, uint64_t height, uint64_t pitch, uint64_t top);
void fbcon_putc(char c);
void fbcon_release(void); /* userspace owns the screen from now on */
void fbcon_panic_screen(void);
/* Draws a message panel over whatever is on screen (crash reports). */
void fbcon_box(const char *text);

#endif
