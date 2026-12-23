#ifndef KOSIX_DEV_INPUT_H
#define KOSIX_DEV_INPUT_H

#include <stddef.h>
#include <stdint.h>

#define VT_COUNT 8
#define VT_FIRST 1
#define VT_GRAPHICS 7
#define VT_ALL (((1u << VT_COUNT) - 1) & ~((1u << VT_FIRST) - 1))

enum input_type {
  INPUT_KEY = 1,
  INPUT_REL = 2,
  INPUT_ABS = 3,
  INPUT_BTN = 4,
  INPUT_VT = 5,
  INPUT_GESTURE = 6, /* code: enum gesture, value: fingers */
};

enum input_axis {
  AXIS_X = 0,
  AXIS_Y = 1,
  AXIS_WHEEL = 2,
  AXIS_HWHEEL = 3,
};

enum gesture {
  GESTURE_SWIPE_LEFT = 0,
  GESTURE_SWIPE_RIGHT = 1,
  GESTURE_SWIPE_UP = 2,
  GESTURE_SWIPE_DOWN = 3,
};

enum vt_op {
  VT_GET = 0,
  VT_SWITCH = 1,
  VT_BIND = 2,
  VT_ALLOW = 3, /* mask of consoles that can be switched to */
};

struct input_event {
  uint8_t type;
  uint8_t reserved;
  uint16_t code;
  int32_t value;
};

void input_push(uint8_t type, uint16_t code, int32_t value);
size_t input_pop(uint32_t mask, struct input_event *out, size_t max);
unsigned vt_active(void);
int vt_switch(unsigned vt);
int vt_allow(uint32_t mask);

#endif
