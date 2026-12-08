#ifndef KOSIX_DEV_INPUT_H
#define KOSIX_DEV_INPUT_H

#include <stddef.h>
#include <stdint.h>

enum input_type {
  INPUT_KEY = 1,
  INPUT_REL = 2,
  INPUT_ABS = 3,
  INPUT_BTN = 4,
};

enum input_axis {
  AXIS_X = 0,
  AXIS_Y = 1,
  AXIS_WHEEL = 2,
};

struct input_event {
  uint8_t type;
  uint8_t reserved;
  uint16_t code;
  int32_t value;
};

void input_push(uint8_t type, uint16_t code, int32_t value);
size_t input_pop(struct input_event *out, size_t max);

#endif
