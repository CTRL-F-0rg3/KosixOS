/*
 * SD Host Controller (SDHCI, PCI class 08/05) driver for SD/SDHC/SDXC and
 * microSD cards: PIO transfers, 4-bit bus, 25 MHz default speed, polled.
 * The card has to be in the slot at boot (no hot-plug yet).
 *
 * Many laptops use Realtek PCIe card readers (RTS5xxx, vendor 10EC class FF)
 * which do not speak SDHCI; those are detected and reported only.
 */
#include "arch.h"
#include "console.h"
#include "dev/blk.h"
#include "dev/pci.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "x86.h"

#define SD_MAX 2

#define R_BLKSIZE 0x04
#define R_BLKCNT 0x06
#define R_ARG 0x08
#define R_XFER 0x0C
#define R_CMD 0x0E
#define R_RESP 0x10
#define R_DATA 0x20
#define R_STATE 0x24
#define R_HOSTCTL 0x28
#define R_POWER 0x29
#define R_CLOCK 0x2C
#define R_TIMEOUT 0x2E
#define R_RESET 0x2F
#define R_NIS 0x30
#define R_EIS 0x32
#define R_NIE 0x34
#define R_EIE 0x36
#define R_NSIG 0x38
#define R_ESIG 0x3A
#define R_CAPS 0x40
#define R_VERSION 0xFE

#define ST_CMD_INHIBIT (1U << 0)
#define ST_DAT_INHIBIT (1U << 1)
#define ST_CARD_IN (1U << 16)

#define NIS_CMD_DONE (1U << 0)
#define NIS_XFER_DONE (1U << 1)
#define NIS_WRITE_READY (1U << 4)
#define NIS_READ_READY (1U << 5)
#define NIS_ERROR (1U << 15)

#define RSP_NONE 0U
#define RSP_136 1U
#define RSP_48 2U
#define RSP_48_BUSY 3U
#define CMD_CRC (1U << 3)
#define CMD_INDEX (1U << 4)
#define CMD_DATA (1U << 5)

#define R1 (RSP_48 | CMD_CRC | CMD_INDEX)
#define R1B (RSP_48_BUSY | CMD_CRC | CMD_INDEX)
#define R2 (RSP_136 | CMD_CRC)
#define R3 RSP_48
#define R6 (RSP_48 | CMD_CRC | CMD_INDEX)
#define R7 (RSP_48 | CMD_CRC | CMD_INDEX)

struct sd {
  volatile uint8_t *regs;
  uint32_t rca;
  bool high_capacity;
  uint64_t blocks;
  unsigned version;
  uint32_t base_mhz;
  char model[48];
};

static struct sd g_sd[SD_MAX];
static unsigned g_count;

static uint8_t r8(struct sd *s, uint32_t o) { return *(volatile uint8_t *)(s->regs + o); }
static uint16_t r16(struct sd *s, uint32_t o) { return *(volatile uint16_t *)(s->regs + o); }
static uint32_t r32(struct sd *s, uint32_t o) { return *(volatile uint32_t *)(s->regs + o); }
static void w8(struct sd *s, uint32_t o, uint8_t v) { *(volatile uint8_t *)(s->regs + o) = v; }
static void w16(struct sd *s, uint32_t o, uint16_t v) { *(volatile uint16_t *)(s->regs + o) = v; }
static void w32(struct sd *s, uint32_t o, uint32_t v) { *(volatile uint32_t *)(s->regs + o) = v; }

static bool wait_clear8(struct sd *s, uint32_t reg, uint8_t mask, unsigned ms) {
  for (unsigned i = 0; i <= ms * 10; i++) {
    if ((r8(s, reg) & mask) == 0) return true;
    udelay(100);
  }
  return false;
}

static void reset_lines(struct sd *s, uint8_t which) {
  w8(s, R_RESET, which);
  wait_clear8(s, R_RESET, which, 100);
}

static bool wait_int(struct sd *s, uint16_t bit, unsigned ms) {
  for (unsigned i = 0; i <= ms * 20; i++) {
    uint16_t st = r16(s, R_NIS);
    if (st & NIS_ERROR) {
      w16(s, R_EIS, r16(s, R_EIS));
      w16(s, R_NIS, st);
      reset_lines(s, 0x06);
      return false;
    }
    if (st & bit) {
      w16(s, R_NIS, bit);
      return true;
    }
    udelay(50);
  }
  return false;
}

static bool command(struct sd *s, uint32_t idx, uint32_t arg, uint32_t flags, uint32_t resp[4]) {
  uint32_t inhibit = ST_CMD_INHIBIT | (((flags & 3U) == RSP_48_BUSY || (flags & CMD_DATA)) ? ST_DAT_INHIBIT : 0);
  for (int i = 0; i < 10000 && (r32(s, R_STATE) & inhibit); i++) udelay(100);
  w16(s, R_NIS, 0xFFFF);
  w16(s, R_EIS, 0xFFFF);
  w32(s, R_ARG, arg);
  w16(s, R_CMD, (uint16_t)((idx << 8) | flags));
  if (!wait_int(s, NIS_CMD_DONE, 1000)) return false;
  if (resp) {
    for (int i = 0; i < 4; i++) resp[i] = r32(s, R_RESP + 4U * i);
  }
  if ((flags & 3U) == RSP_48_BUSY) wait_int(s, NIS_XFER_DONE, 1000);
  return true;
}

static bool app_command(struct sd *s, uint32_t idx, uint32_t arg, uint32_t flags, uint32_t resp[4]) {
  return command(s, 55, s->rca << 16, R1, NULL) && command(s, idx, arg, flags, resp);
}

static bool set_clock(struct sd *s, uint32_t khz) {
  w16(s, R_CLOCK, 0);
  uint32_t base_khz = s->base_mhz * 1000U;
  uint32_t div = 0;
  if (base_khz > khz) {
    if (s->version >= 2) {
      div = (base_khz + 2 * khz - 1) / (2 * khz);
      if (div > 0x3FF) div = 0x3FF;
    } else {
      div = 1;
      while (div < 0x80 && base_khz / (2 * div) > khz) div <<= 1;
    }
  }
  uint16_t v = (uint16_t)(((div & 0xFF) << 8) | ((div >> 8) & 3U) << 6 | 1U);
  w16(s, R_CLOCK, v);
  for (int i = 0; i < 200 && !(r16(s, R_CLOCK) & 2U); i++) udelay(100);
  if (!(r16(s, R_CLOCK) & 2U)) return false;
  w16(s, R_CLOCK, v | 4U);
  udelay(1000);
  return true;
}

/* R2 responses arrive without the CRC byte: CSD bit n sits at bit n-8. */
static uint32_t csd_bits(const uint32_t r[4], unsigned hi, unsigned lo) {
  uint32_t out = 0;
  for (unsigned b = hi + 1; b-- > lo;) {
    unsigned n = b - 8;
    out = (out << 1) | ((r[n / 32] >> (n % 32)) & 1U);
  }
  return out;
}

static bool card_init(struct sd *s) {
  uint32_t r[4];
  command(s, 0, 0, RSP_NONE, NULL);
  udelay(2000);
  bool v2 = command(s, 8, 0x1AA, R7, r) && (r[0] & 0xFFF) == 0x1AA;
  if (!v2) reset_lines(s, 0x02);

  uint32_t ocr = 0;
  for (int i = 0; i < 100; i++) {
    if (!app_command(s, 41, (v2 ? 0x40000000U : 0) | 0x00FF8000U, R3, r)) return false;
    ocr = r[0];
    if (ocr & 0x80000000U) break;
    mdelay(10);
  }
  if (!(ocr & 0x80000000U)) return false;
  s->high_capacity = (ocr & 0x40000000U) != 0;

  if (!command(s, 2, 0, R2, r)) return false;
  /* CID: product name bytes 103:64 (5 chars) */
  char name[6];
  for (int i = 0; i < 5; i++) name[i] = (char)csd_bits(r, 103 - 8 * i, 96 - 8 * i);
  name[5] = 0;
  if (!command(s, 3, 0, R6, r)) return false;
  s->rca = r[0] >> 16;
  if (!command(s, 9, s->rca << 16, R2, r)) return false;
  if (csd_bits(r, 127, 126) == 1) {
    s->blocks = ((uint64_t)csd_bits(r, 69, 48) + 1) * 1024ULL;
  } else {
    uint64_t c_size = csd_bits(r, 73, 62);
    uint64_t mult = csd_bits(r, 49, 47);
    uint64_t bl_len = csd_bits(r, 83, 80);
    s->blocks = ((c_size + 1) << (mult + 2)) << bl_len >> 9;
  }
  if (!command(s, 7, s->rca << 16, R1B, NULL)) return false;
  if (app_command(s, 6, 2, R1, NULL)) w8(s, R_HOSTCTL, (uint8_t)(r8(s, R_HOSTCTL) | 0x02));
  if (!s->high_capacity) command(s, 16, 512, R1, NULL);
  set_clock(s, 25000);

  size_t n = 0;
  const char *prefix = "karta SD ";
  while (prefix[n]) {
    s->model[n] = prefix[n];
    n++;
  }
  for (int i = 0; name[i] && n + 1 < sizeof(s->model); i++) {
    if (name[i] >= 0x20 && name[i] < 0x7F) s->model[n++] = name[i];
  }
  s->model[n] = 0;
  return s->blocks > 0;
}

static int32_t transfer(struct sd *s, bool write, uint64_t lba, uint32_t count, uint64_t phys) {
  uint8_t *buf = phys_to_virt(phys);
  for (uint32_t b = 0; b < count; b++) {
    uint64_t addr = s->high_capacity ? lba + b : (lba + b) * 512ULL;
    w16(s, R_BLKSIZE, 512);
    w16(s, R_BLKCNT, 1);
    w16(s, R_XFER, write ? 0 : (1U << 4));
    if (!command(s, write ? 24 : 17, (uint32_t)addr, R1 | CMD_DATA, NULL)) return -1;
    if (!wait_int(s, write ? NIS_WRITE_READY : NIS_READ_READY, 1000)) return -1;
    uint32_t *words = (uint32_t *)(buf + (uint64_t)b * 512ULL);
    for (int i = 0; i < 128; i++) {
      if (write) {
        w32(s, R_DATA, words[i]);
      } else {
        words[i] = r32(s, R_DATA);
      }
    }
    if (!wait_int(s, NIS_XFER_DONE, 2000)) return -1;
  }
  return 0;
}

static int32_t op_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return transfer(ctx, false, lba, count, phys);
}

static int32_t op_write(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return transfer(ctx, true, lba, count, phys);
}

static int32_t op_flush(void *ctx) {
  (void)ctx;
  return 0;
}

static const struct blk_ops g_ops = {op_read, op_write, op_flush};

static bool slot_init(struct sd *s, uint64_t bar) {
  s->regs = vmm_map_mmio(bar, 0x100);
  if (s->regs == NULL) return false;
  s->version = r16(s, R_VERSION) & 0xFF;
  reset_lines(s, 0x01);
  uint32_t caps = r32(s, R_CAPS);
  s->base_mhz = s->version >= 2 ? (caps >> 8) & 0xFF : (caps >> 8) & 0x3F;
  if (s->base_mhz == 0) s->base_mhz = 50;
  w16(s, R_NIE, 0xFFFF);
  w16(s, R_EIE, 0xFFFF);
  w16(s, R_NSIG, 0);
  w16(s, R_ESIG, 0);
  if (!(r32(s, R_STATE) & ST_CARD_IN)) {
    kprintf("[sd] czytnik SDHCI bez karty (włóż kartę przed uruchomieniem)\n");
    return false;
  }
  uint8_t volt = (caps & (1U << 24)) ? 0x0E : (caps & (1U << 25)) ? 0x0C : 0x0A;
  w8(s, R_POWER, volt);
  w8(s, R_POWER, (uint8_t)(volt | 1U));
  mdelay(20);
  w8(s, R_TIMEOUT, 0x0E);
  if (!set_clock(s, 400)) return false;
  mdelay(5);
  return card_init(s);
}

static bool visit(const pci_dev_t *dev, void *ctx) {
  (void)ctx;
  if (dev->vendor == 0x10EC && (dev->class_code == 0xFF || dev->class_code == 0x08) && (dev->device & 0xFF00) == 0x5200) {
    kprintf("[sd] czytnik Realtek RTS%04x (PCIe) - nieobsługiwany, karta SD niedostępna\n", dev->device);
    return true;
  }
  if (dev->class_code != 0x08 || dev->subclass != 0x05 || g_count >= SD_MAX) return true;
  pci_enable_bus_master(dev);
  uint32_t slot_info = pci_read32(dev->bus, dev->slot, dev->func, 0x40);
  unsigned first_bar = slot_info & 7U;
  struct sd *s = &g_sd[g_count];
  memset(s, 0, sizeof(*s));
  uint64_t bar = pci_bar(dev, first_bar < 6 ? first_bar : 0);
  if (bar == 0 || !slot_init(s, bar)) return true;
  g_count++;
  blk_register(BLK_SD, s->model, 512, s->blocks, 128, BLK_F_REMOVABLE, &g_ops, s);
  return true;
}

uint32_t sdhci_init(void) {
  pci_enumerate(visit, NULL);
  return g_count;
}
