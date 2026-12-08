#include "dev/hid.h"
#include "dev/input.h"
#include "kstring.h"

#define PAGE_DESKTOP 0x01
#define PAGE_BUTTON 0x09
#define USAGE_X 0x30
#define USAGE_Y 0x31
#define USAGE_WHEEL 0x38
#define MAX_USAGES 16

void hid_init_keyboard(hid_dev_t *dev) {
  memset(dev, 0, sizeof(*dev));
  dev->keyboard = true;
}

static int32_t sign_extend(uint32_t v, uint8_t bits) {
  if (bits == 0 || bits >= 32) return (int32_t)v;
  uint32_t m = 1U << (bits - 1);
  return (int32_t)((v ^ m) - m);
}

static uint32_t item_u(const uint8_t *p, uint8_t size) {
  uint32_t v = 0;
  for (uint8_t i = 0; i < size; i++) v |= (uint32_t)p[i] << (8 * i);
  return v;
}

struct parse_state {
  uint16_t page;
  int32_t lmin;
  int32_t lmax;
  uint8_t rsize;
  uint8_t rcount;
  uint8_t rid;
  uint32_t usages[MAX_USAGES];
  uint8_t nusages;
  uint32_t umin;
  uint32_t umax;
  bool has_range;
  uint16_t bits;
};

static void take_field(hid_dev_t *dev, struct parse_state *s, uint32_t usage, uint16_t bit, bool rel) {
  uint16_t page = usage >> 16 ? (uint16_t)(usage >> 16) : s->page;
  usage &= 0xFFFF;
  hid_field_t *f = NULL;
  if (page == PAGE_DESKTOP && usage == USAGE_X) f = &dev->x;
  if (page == PAGE_DESKTOP && usage == USAGE_Y) f = &dev->y;
  if (page == PAGE_DESKTOP && usage == USAGE_WHEEL) f = &dev->wheel;
  if (f == NULL || f->present) return;
  f->present = true;
  f->relative = rel;
  f->bit = bit;
  f->size = s->rsize;
  f->min = s->lmin;
  f->max = s->lmax;
  if (dev->report_id == 0) dev->report_id = s->rid;
}

static void input_item(hid_dev_t *dev, struct parse_state *s, uint32_t flags) {
  bool constant = flags & 1;
  bool rel = (flags & 4) != 0;
  if (!constant && s->page == PAGE_BUTTON && dev->buttons_count == 0) {
    dev->buttons_bit = s->bits;
    dev->buttons_count = s->rcount > 8 ? 8 : s->rcount;
  } else if (!constant) {
    for (uint8_t i = 0; i < s->rcount; i++) {
      uint32_t usage;
      if (s->has_range) {
        usage = s->umin + i;
        if (usage > s->umax) break;
      } else if (s->nusages > 0) {
        usage = s->usages[i < s->nusages ? i : s->nusages - 1];
      } else {
        break;
      }
      take_field(dev, s, usage, (uint16_t)(s->bits + i * s->rsize), rel);
    }
  }
  s->bits = (uint16_t)(s->bits + s->rsize * s->rcount);
}

bool hid_init_pointer(hid_dev_t *dev, const uint8_t *desc, uint16_t len) {
  memset(dev, 0, sizeof(*dev));
  struct parse_state s;
  memset(&s, 0, sizeof(s));
  bool target_found = false;
  for (uint16_t i = 0; i < len;) {
    uint8_t prefix = desc[i];
    if (prefix == 0xFE) {
      if (i + 2 >= len) break;
      i = (uint16_t)(i + 3 + desc[i + 1]);
      continue;
    }
    uint8_t size = (uint8_t)((prefix & 3) == 3 ? 4 : (prefix & 3));
    if (i + 1 + size > len) break;
    uint32_t v = item_u(desc + i + 1, size);
    uint8_t tag = prefix & 0xFC;
    switch (tag) {
      case 0x04: s.page = (uint16_t)v; break;
      case 0x14: s.lmin = sign_extend(v, (uint8_t)(size * 8)); break;
      case 0x24: s.lmax = s.lmin < 0 ? sign_extend(v, (uint8_t)(size * 8)) : (int32_t)v; break;
      case 0x74: s.rsize = (uint8_t)v; break;
      case 0x94: s.rcount = (uint8_t)v; break;
      case 0x84:
        if (target_found) goto done;
        s.rid = (uint8_t)v;
        s.bits = 8;
        break;
      case 0x08:
        if (s.nusages < MAX_USAGES) s.usages[s.nusages++] = v;
        break;
      case 0x18: s.umin = v; s.has_range = true; break;
      case 0x28: s.umax = v; s.has_range = true; break;
      case 0x80:
        input_item(dev, &s, v);
        if (dev->x.present && dev->y.present) target_found = true;
        s.nusages = 0;
        s.has_range = false;
        break;
      case 0x90:
      case 0xB0:
      case 0xA0:
      case 0xC0:
        s.nusages = 0;
        s.has_range = false;
        break;
      default:
        break;
    }
    i = (uint16_t)(i + 1 + size);
  }
done:
  if (!dev->x.present || !dev->y.present) return false;
  if (dev->report_id == 0 && s.rid != 0) dev->report_id = s.rid;
  return true;
}

static uint32_t extract(const uint8_t *data, uint32_t len, uint16_t bit, uint8_t size) {
  uint32_t v = 0;
  for (uint8_t i = 0; i < size && i < 32; i++) {
    uint32_t b = bit + i;
    if (b / 8 >= len) break;
    v |= (uint32_t)((data[b / 8] >> (b % 8)) & 1) << i;
  }
  return v;
}

static int32_t field_value(const hid_field_t *f, const uint8_t *data, uint32_t len) {
  uint32_t raw = extract(data, len, f->bit, f->size);
  return f->min < 0 ? sign_extend(raw, f->size) : (int32_t)raw;
}

static void emit_axis(const hid_field_t *f, uint16_t axis, const uint8_t *data, uint32_t len) {
  if (!f->present) return;
  int32_t v = field_value(f, data, len);
  if (f->relative) {
    if (v != 0) input_push(INPUT_REL, axis, v);
    return;
  }
  int64_t range = (int64_t)f->max - f->min;
  if (range <= 0) return;
  input_push(INPUT_ABS, axis, (int32_t)(((int64_t)(v - f->min) * 32767) / range));
}

static bool contains(const uint8_t *keys, uint8_t key) {
  for (int i = 2; i < 8; i++) {
    if (keys[i] == key) return true;
  }
  return false;
}

static void keyboard_report(hid_dev_t *dev, const uint8_t *data, uint32_t len) {
  uint8_t cur[8] = {0};
  memcpy(cur, data, len < 8 ? len : 8);
  if (cur[2] == 1) return;
  uint8_t changed = cur[0] ^ dev->prev[0];
  for (int i = 0; i < 8; i++) {
    if (changed & (1U << i)) input_push(INPUT_KEY, (uint16_t)(0xE0 + i), (cur[0] >> i) & 1);
  }
  for (int i = 2; i < 8; i++) {
    if (dev->prev[i] > 3 && !contains(cur, dev->prev[i])) input_push(INPUT_KEY, dev->prev[i], 0);
  }
  for (int i = 2; i < 8; i++) {
    if (cur[i] > 3 && !contains(dev->prev, cur[i])) input_push(INPUT_KEY, cur[i], 1);
  }
  memcpy(dev->prev, cur, 8);
}

static void pointer_report(hid_dev_t *dev, const uint8_t *data, uint32_t len) {
  if (dev->report_id) {
    if (len == 0 || data[0] != dev->report_id) return;
  }
  emit_axis(&dev->x, AXIS_X, data, len);
  emit_axis(&dev->y, AXIS_Y, data, len);
  if (dev->wheel.present) {
    int32_t w = field_value(&dev->wheel, data, len);
    if (w != 0) input_push(INPUT_REL, AXIS_WHEEL, w);
  }
  uint8_t buttons = (uint8_t)extract(data, len, dev->buttons_bit, dev->buttons_count);
  uint8_t changed = buttons ^ dev->prev_buttons;
  for (int i = 0; i < dev->buttons_count; i++) {
    if (changed & (1U << i)) input_push(INPUT_BTN, (uint16_t)i, (buttons >> i) & 1);
  }
  dev->prev_buttons = buttons;
}

void hid_report(hid_dev_t *dev, const uint8_t *data, uint32_t len) {
  if (dev->keyboard) {
    keyboard_report(dev, data, len);
  } else {
    pointer_report(dev, data, len);
  }
}
