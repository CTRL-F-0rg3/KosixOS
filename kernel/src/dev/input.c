#include "dev/input.h"
#include "proc.h"

#define INPUT_RING 512

static struct input_event g_ring[INPUT_RING];
static unsigned g_head;
static unsigned g_count;

void input_push(uint8_t type, uint16_t code, int32_t value) {
  if (g_count == INPUT_RING) {
    g_head = (g_head + 1) % INPUT_RING;
    g_count--;
  }
  struct input_event *e = &g_ring[(g_head + g_count) % INPUT_RING];
  e->type = type;
  e->reserved = 0;
  e->code = code;
  e->value = value;
  g_count++;
  proc_wake_waiting(W_INPUT, 0);
}

size_t input_pop(struct input_event *out, size_t max) {
  size_t n = 0;
  while (n < max && g_count > 0) {
    out[n++] = g_ring[g_head];
    g_head = (g_head + 1) % INPUT_RING;
    g_count--;
  }
  return n;
}
