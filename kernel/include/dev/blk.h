#ifndef KOSIX_DEV_BLK_H
#define KOSIX_DEV_BLK_H

#include <stdbool.h>
#include <stdint.h>

/*
 * Block layer. Every disk is addressed in 512-byte sectors no matter what
 * its native block size is; blk.c translates for 4 KiB-sector drives.
 * Buffers handed to drivers are physically contiguous.
 */

#define BLK_MAX 16
#define BLK_SECTOR 512U

enum blk_kind { BLK_RAM = 1, BLK_AHCI = 2, BLK_NVME = 3, BLK_SD = 4, BLK_USB = 5 };

#define BLK_F_READONLY (1U << 0)
#define BLK_F_RAM (1U << 1)
#define BLK_F_LIVE_MEDIUM (1U << 2)
#define BLK_F_REMOVABLE (1U << 3)
#define BLK_F_GONE (1U << 4) /* unplugged: every request fails */

struct blk_ops {
  /* lba and count are in native blocks. */
  int32_t (*read)(void *ctx, uint64_t lba, uint32_t count, uint64_t phys);
  int32_t (*write)(void *ctx, uint64_t lba, uint32_t count, uint64_t phys);
  int32_t (*flush)(void *ctx);
};

struct blk_dev {
  bool used;
  enum blk_kind kind;
  uint32_t flags;
  uint32_t block_size;  /* native block size, power of two >= 512 */
  uint64_t blocks;      /* native blocks */
  uint32_t max_blocks;  /* per request, 0 = no limit */
  char model[48];
  const struct blk_ops *ops;
  void *ctx;
};

/* Exchanged with userspace by SYS_BLK_INFO. */
struct blk_info {
  uint64_t sectors;
  uint64_t sector_size;
  char model[48];
  uint64_t flags;
  uint64_t kind;
};

int blk_register(enum blk_kind kind, const char *model, uint32_t block_size, uint64_t blocks,
                 uint32_t max_blocks, uint32_t flags, const struct blk_ops *ops, void *ctx);
int blk_register_ram(const char *model, void *base, uint64_t size, uint32_t flags);
void blk_set_live(bool live);
void blk_set_gone(int idx);
bool blk_live(void);
/* Live mode: lets one physical disk be written (the installer). */
int blk_unlock(uint32_t idx);
uint32_t blk_count(void);
const struct blk_dev *blk_get(uint32_t idx);
int32_t blk_info(uint32_t idx, struct blk_info *out);
/* count is in 512-byte sectors, phys must be contiguous and 4 KiB aligned. */
int32_t blk_read(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys);
int32_t blk_write(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys);
int32_t blk_flush(uint32_t idx);

/* Drivers */
uint32_t ahci_init(void);
uint32_t ahci_disk_count(void);
int32_t ahci_disk_info(uint32_t idx, uint64_t *sectors, char *model);
int32_t ahci_read(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys);
int32_t ahci_write(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys);
int32_t ahci_flush(uint32_t idx);
void ahci_register_all(void);

uint32_t nvme_init(void);
uint32_t sdhci_init(void);

#endif
