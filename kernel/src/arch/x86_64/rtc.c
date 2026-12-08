#include "arch.h"
#include "x86.h"
#include <stdbool.h>

static uint8_t cmos(uint8_t reg) {
  outb(0x70, reg);
  return inb(0x71);
}

static uint8_t bcd(uint8_t v, bool binary) { return binary ? v : (uint8_t)((v & 0x0F) + (v >> 4) * 10); }

static uint64_t days_from_civil(int64_t y, unsigned m, unsigned d) {
  y -= m <= 2;
  int64_t era = (y >= 0 ? y : y - 399) / 400;
  unsigned yoe = (unsigned)(y - era * 400);
  unsigned doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
  unsigned doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
  return (uint64_t)(era * 146097 + (int64_t)doe - 719468);
}

uint64_t rtc_unix_time(void) {
  while (cmos(0x0A) & 0x80) cpu_relax();
  uint8_t sec = cmos(0x00), min = cmos(0x02), hour = cmos(0x04);
  uint8_t day = cmos(0x07), mon = cmos(0x08), year = cmos(0x09);
  uint8_t regb = cmos(0x0B);
  bool binary = (regb & 0x04) != 0;
  bool pm = (hour & 0x80) != 0;
  hour = bcd(hour & 0x7F, binary);
  if (!(regb & 0x02)) {
    hour %= 12;
    if (pm) hour += 12;
  }
  int64_t y = 2000 + bcd(year, binary);
  uint64_t days = days_from_civil(y, bcd(mon, binary), bcd(day, binary));
  return days * 86400ULL + hour * 3600ULL + bcd(min, binary) * 60ULL + bcd(sec, binary);
}
