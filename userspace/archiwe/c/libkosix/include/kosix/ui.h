#ifndef KOSIX_UI_H
#define KOSIX_UI_H

#include <stdbool.h>
#include <stdint.h>

#include "kosix/ipc.h"

#ifdef __cplusplus
extern "C" {
#endif

enum kx_key {
	KX_KEY_A = 0x04,
	KX_KEY_D = 0x07,
	KX_KEY_E = 0x08,
	KX_KEY_P = 0x13,
	KX_KEY_Q = 0x14,
	KX_KEY_R = 0x15,
	KX_KEY_S = 0x16,
	KX_KEY_W = 0x1A,
	KX_KEY_ENTER = 0x28,
	KX_KEY_ESCAPE = 0x29,
	KX_KEY_BACKSPACE = 0x2A,
	KX_KEY_TAB = 0x2B,
	KX_KEY_SPACE = 0x2C,
	KX_KEY_RIGHT = 0x4F,
	KX_KEY_LEFT = 0x50,
	KX_KEY_DOWN = 0x51,
	KX_KEY_UP = 0x52,
	KX_KEY_LCTRL = 0xE0,
	KX_KEY_LSHIFT = 0xE1,
	KX_KEY_LALT = 0xE2,
	KX_KEY_RCTRL = 0xE4,
};

enum kx_mod {
	KX_MOD_SHIFT = 1,
	KX_MOD_CTRL = 2,
	KX_MOD_ALT = 4,
	KX_MOD_LOGO = 8,
};

enum kx_event_type {
	KX_EVENT_NONE,
	KX_EVENT_RESIZE,
	KX_EVENT_KEY,
	KX_EVENT_POINTER_MOVE,
	KX_EVENT_POINTER_DOWN,
	KX_EVENT_POINTER_UP,
	KX_EVENT_SCROLL,
	KX_EVENT_CLOSE,
	/* x, y carry the movement while the window holds KX_GRAB_RELATIVE */
	KX_EVENT_POINTER_RELATIVE,
};

enum kx_grab {
	KX_GRAB_NONE,
	KX_GRAB_INPUT,
	KX_GRAB_LOCK,
	/* hides the cursor and reports raw movement; Super gives it back */
	KX_GRAB_RELATIVE,
};

struct kx_event {
	enum kx_event_type type;
	int x, y;
	int width, height;
	int button;
	int scroll;
	uint16_t key;
	bool pressed;
	bool repeat;
	uint32_t text;
	uint8_t mods;
	int scroll_x;
};

struct kx_canvas {
	uint32_t *pixels;
	int width;
	int height;
	int stride;
};

struct kx_window {
	uint64_t surface;
	struct kx_shm shm;
	struct kx_canvas canvas;
	bool closed;
};

bool kx_ui_connect(void);
int kx_ui_screen_width(void);
int kx_ui_screen_height(void);

bool kx_window_open(struct kx_window *w, int width, int height, const char *title);
void kx_window_close(struct kx_window *w);
void kx_window_set_title(struct kx_window *w, const char *title);
void kx_window_present(struct kx_window *w);
void kx_window_present_rect(struct kx_window *w, int x, int y, int width, int height);
void kx_window_grab(struct kx_window *w, enum kx_grab mode);
/* Image shown for the window in the dock: a file (SVG, PNG, QOI…, path up
 * to 40 bytes), or ARGB pixels the library saves under /tmp/ikony. */
void kx_window_set_icon(struct kx_window *w, const char *path);
void kx_window_set_icon_pixels(struct kx_window *w, const uint32_t *argb, int width, int height);

bool kx_ui_next_event(struct kx_window *w, struct kx_event *ev, uint64_t timeout_ms);

#ifdef __cplusplus
}
#endif

#endif
