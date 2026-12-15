#ifndef KOSIX_DEV_HID_H
#define KOSIX_DEV_HID_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct hid_field {
  bool present;
  bool relative;
  uint16_t bit;
  uint8_t size;
  int32_t min;
  int32_t max;
} hid_field_t;

typedef struct hid_dev {
  bool keyboard;
  uint8_t report_id;
  hid_field_t x;
  hid_field_t y;
  hid_field_t wheel;
  uint16_t buttons_bit;
  uint8_t buttons_count;
  uint8_t prev[8];
  uint8_t prev_buttons;
} hid_dev_t;

void hid_init_keyboard(hid_dev_t *dev);
bool hid_init_pointer(hid_dev_t *dev, const uint8_t *desc, uint16_t len);
void hid_report(hid_dev_t *dev, const uint8_t *data, uint32_t len);
void hid_describe(const hid_dev_t *dev, char *out, size_t max);

#endif
