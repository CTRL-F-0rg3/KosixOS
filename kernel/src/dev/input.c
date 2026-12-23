#include "dev/input.h"
#include "proc.h"

#define INPUT_RING 512

#define USAGE_F1 0x3A
#define USAGE_LCTRL 0xE0
#define USAGE_LALT 0xE2
#define USAGE_RCTRL 0xE4
#define USAGE_RALT 0xE6

struct ring {
  struct input_event ev[INPUT_RING];
  unsigned head;
  unsigned count;
};

static struct ring g_rings[VT_COUNT];
static unsigned g_active = VT_GRAPHICS;
static uint32_t g_allowed = VT_ALL;
static bool g_ctrl[2];
static bool g_alt[2];

static void ring_put(struct ring *r, uint8_t type, uint16_t code, int32_t value) {
  if (r->count == INPUT_RING) {
    r->head = (r->head + 1) % INPUT_RING;
    r->count--;
  }
  struct input_event *e = &r->ev[(r->head + r->count) % INPUT_RING];
  e->type = type;
  e->reserved = 0;
  e->code = code;
  e->value = value;
  r->count++;
}

unsigned vt_active(void) { return g_active; }

int vt_switch(unsigned vt) {
  if (vt < VT_FIRST || vt >= VT_COUNT || !(g_allowed & (1u << vt))) return -1;
  if (vt == g_active) return 0;
  ring_put(&g_rings[g_active], INPUT_VT, (uint16_t)g_active, 0);
  g_active = vt;
  ring_put(&g_rings[vt], INPUT_VT, (uint16_t)vt, 1);
  proc_wake_waiting(W_INPUT, 0);
  return 0;
}

int vt_allow(uint32_t mask) {
  mask &= VT_ALL;
  if (mask == 0) return -1;
  g_allowed = mask;
  return 0;
}

static bool track_modifier(uint16_t code, bool down) {
  switch (code) {
  case USAGE_LCTRL: g_ctrl[0] = down; return true;
  case USAGE_RCTRL: g_ctrl[1] = down; return true;
  case USAGE_LALT: g_alt[0] = down; return true;
  case USAGE_RALT: g_alt[1] = down; return true;
  default: return false;
  }
}

static bool switch_key(uint16_t code, bool down) {
  if (code < USAGE_F1 || code >= USAGE_F1 + VT_GRAPHICS) return false;
  bool ctrl = g_ctrl[0] || g_ctrl[1];
  bool alt = g_alt[0] || g_alt[1];
  bool text = g_active != VT_GRAPHICS;
  if (!alt || (!ctrl && !text)) return false;
  if (down) vt_switch(code - USAGE_F1 + 1);
  return true;
}

void input_push(uint8_t type, uint16_t code, int32_t value) {
  if (type == INPUT_KEY) {
    track_modifier(code, value != 0);
    if (switch_key(code, value != 0)) return;
  }
  ring_put(&g_rings[g_active], type, code, value);
  proc_wake_waiting(W_INPUT, 0);
}

size_t input_pop(uint32_t mask, struct input_event *out, size_t max) {
  size_t n = 0;
  for (unsigned vt = 0; vt < VT_COUNT && n < max; vt++) {
    if (!(mask & (1u << vt))) continue;
    struct ring *r = &g_rings[vt];
    while (n < max && r->count > 0) {
      out[n++] = r->ev[r->head];
      r->head = (r->head + 1) % INPUT_RING;
      r->count--;
    }
  }
  return n;
}
