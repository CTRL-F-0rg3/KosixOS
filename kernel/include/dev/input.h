#ifndef KOSIX_DEV_INPUT_H
#define KOSIX_DEV_INPUT_H

#include <stddef.h>
#include <stdint.h>

#define VT_COUNT 8
#define VT_FIRST 1
#define VT_GRAPHICS 7

enum input_type {
  INPUT_KEY = 1,
  INPUT_REL = 2,
  INPUT_ABS = 3,
  INPUT_BTN = 4,
  INPUT_VT = 5,
};

enum input_axis {
  AXIS_X = 0,
  AXIS_Y = 1,
  AXIS_WHEEL = 2,
};

enum vt_op {
  VT_GET = 0,
  VT_SWITCH = 1,
  VT_BIND = 2,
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

#endif
