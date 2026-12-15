#include "dev/blk.h"
#include "console.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "x86.h"

static struct blk_dev g_devs[BLK_MAX];
static uint32_t g_count;
static bool g_live;
static uint64_t g_scratch;      /* one native block for unaligned I/O */
static uint32_t g_scratch_size; /* bytes */

int blk_register(enum blk_kind kind, const char *model, uint32_t block_size, uint64_t blocks,
                 uint32_t max_blocks, uint32_t flags, const struct blk_ops *ops, void *ctx) {
  if (g_count >= BLK_MAX || block_size < BLK_SECTOR || (block_size & (block_size - 1)) != 0 || ops == NULL) return -1;
  if (block_size > g_scratch_size) {
    uint64_t phys = pmm_alloc_pages_zeroed((block_size + 4095) / 4096);
    if (phys == 0) return -1;
    if (g_scratch) pmm_free_pages(g_scratch, (g_scratch_size + 4095) / 4096);
    g_scratch = phys;
    g_scratch_size = block_size;
  }
  struct blk_dev *d = &g_devs[g_count];
  memset(d, 0, sizeof(*d));
  d->used = true;
  d->kind = kind;
  d->flags = flags;
  if (g_live && kind != BLK_RAM) d->flags |= BLK_F_READONLY;
  d->block_size = block_size;
  d->blocks = blocks;
  d->max_blocks = max_blocks;
  d->ops = ops;
  d->ctx = ctx;
  size_t n = 0;
  while (model && model[n] && n + 1 < sizeof(d->model)) {
    d->model[n] = model[n];
    n++;
  }
  static const char *const kinds[] = {"?", "ram", "ahci", "nvme", "sd", "usb"};
  kprintf("[blk] %u: %s %s, %lu MiB, blok %u B%s\n", g_count, kinds[kind], d->model,
          blocks * block_size >> 20, block_size, (d->flags & BLK_F_READONLY) ? ", tylko odczyt" : "");
  return (int)g_count++;
}

void blk_set_gone(int idx) {
  if (idx < 0 || (uint32_t)idx >= g_count) return;
  g_devs[idx].flags |= BLK_F_GONE | BLK_F_READONLY;
  kprintf("[blk] %d: %s odłączony\n", idx, g_devs[idx].model);
}

/* ------------------------------------------------------------ ramdisk */

struct ramdisk {
  uint8_t *base;
  uint64_t size;
};

static struct ramdisk g_rams[4];
static unsigned g_ram_count;

static int32_t ram_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  struct ramdisk *r = ctx;
  memcpy(phys_to_virt(phys), r->base + lba * BLK_SECTOR, (uint64_t)count * BLK_SECTOR);
  return 0;
}

static int32_t ram_write(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  struct ramdisk *r = ctx;
  memcpy(r->base + lba * BLK_SECTOR, phys_to_virt(phys), (uint64_t)count * BLK_SECTOR);
  return 0;
}

static int32_t ram_flush(void *ctx) {
  (void)ctx;
  return 0;
}

static const struct blk_ops g_ram_ops = {ram_read, ram_write, ram_flush};

int blk_register_ram(const char *model, void *base, uint64_t size, uint32_t flags) {
  if (g_ram_count >= sizeof(g_rams) / sizeof(g_rams[0]) || size < BLK_SECTOR) return -1;
  struct ramdisk *r = &g_rams[g_ram_count++];
  r->base = base;
  r->size = size;
  return blk_register(BLK_RAM, model, BLK_SECTOR, size / BLK_SECTOR, 0, flags | BLK_F_RAM, &g_ram_ops, r);
}

/* -------------------------------------------------------------- core */

void blk_set_live(bool live) {
  g_live = live;
  for (uint32_t i = 0; i < g_count; i++) {
    if (live && g_devs[i].kind != BLK_RAM) g_devs[i].flags |= BLK_F_READONLY;
  }
}

bool blk_live(void) { return g_live; }

int blk_unlock(uint32_t idx) {
  if (!g_live || idx >= g_count) return -1;
  struct blk_dev *d = &g_devs[idx];
  if (d->kind == BLK_RAM || (d->flags & BLK_F_GONE)) return -1;
  d->flags &= ~BLK_F_READONLY;
  kprintf("[blk] %u: %s odblokowany do zapisu (instalacja)\n", idx, d->model);
  return 0;
}
uint32_t blk_count(void) { return g_count; }

const struct blk_dev *blk_get(uint32_t idx) { return idx < g_count ? &g_devs[idx] : NULL; }

int32_t blk_info(uint32_t idx, struct blk_info *out) {
  const struct blk_dev *d = blk_get(idx);
  if (d == NULL) return -1;
  memset(out, 0, sizeof(*out));
  out->sectors = d->blocks * (d->block_size / BLK_SECTOR);
  out->sector_size = BLK_SECTOR;
  memcpy(out->model, d->model, sizeof(out->model));
  out->flags = d->flags;
  out->kind = d->kind;
  return 0;
}

static int32_t native_io(struct blk_dev *d, bool write, uint64_t lba, uint32_t count, uint64_t phys) {
  while (count > 0) {
    uint32_t n = d->max_blocks ? (count < d->max_blocks ? count : d->max_blocks) : count;
    int32_t rc = write ? d->ops->write(d->ctx, lba, n, phys) : d->ops->read(d->ctx, lba, n, phys);
    if (rc != 0) return rc;
    lba += n;
    count -= n;
    phys += (uint64_t)n * d->block_size;
  }
  return 0;
}

static int32_t io(uint32_t idx, bool write, uint64_t lba, uint32_t count, uint64_t phys) {
  if (idx >= g_count || count == 0) return -1;
  struct blk_dev *d = &g_devs[idx];
  if (d->flags & BLK_F_GONE) return -1;
  if (write && (d->flags & BLK_F_READONLY)) return -2;
  uint32_t per = d->block_size / BLK_SECTOR;
  uint64_t total = d->blocks * per;
  if (lba >= total || count > total - lba) return -1;

  uint64_t flags = irq_save();
  int32_t rc = 0;
  if (per == 1) {
    rc = native_io(d, write, lba, count, phys);
  } else {
    /* 4Kn and friends: whole aligned blocks go straight through, the
       partial head and tail are staged in the scratch block. */
    uint8_t *buf = phys_to_virt(phys);
    uint8_t *scratch = phys_to_virt(g_scratch);
    while (count > 0 && rc == 0) {
      uint64_t blk = lba / per;
      uint32_t off = (uint32_t)(lba % per);
      if (off == 0 && count >= per) {
        uint32_t whole = count / per;
        rc = native_io(d, write, blk, whole, phys);
        buf += (uint64_t)whole * d->block_size;
        phys += (uint64_t)whole * d->block_size;
        lba += (uint64_t)whole * per;
        count -= whole * per;
        continue;
      }
      uint32_t n = per - off;
      if (n > count) n = count;
      rc = native_io(d, false, blk, 1, g_scratch);
      if (rc != 0) break;
      if (write) {
        memcpy(scratch + off * BLK_SECTOR, buf, (uint64_t)n * BLK_SECTOR);
        rc = native_io(d, true, blk, 1, g_scratch);
      } else {
        memcpy(buf, scratch + off * BLK_SECTOR, (uint64_t)n * BLK_SECTOR);
      }
      buf += (uint64_t)n * BLK_SECTOR;
      phys += (uint64_t)n * BLK_SECTOR;
      lba += n;
      count -= n;
    }
  }
  irq_restore(flags);
  return rc;
}

int32_t blk_read(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys) { return io(idx, false, lba, count, phys); }
int32_t blk_write(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys) { return io(idx, true, lba, count, phys); }

int32_t blk_flush(uint32_t idx) {
  if (idx >= g_count) return -1;
  struct blk_dev *d = &g_devs[idx];
  if (d->flags & BLK_F_READONLY) return 0;
  uint64_t flags = irq_save();
  int32_t rc = d->ops->flush(d->ctx);
  irq_restore(flags);
  return rc;
}

/* -------------------------------------------------------------- AHCI */

static int32_t ahci_op_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return ahci_read((uint32_t)(uintptr_t)ctx, lba, count, phys);
}
static int32_t ahci_op_write(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return ahci_write((uint32_t)(uintptr_t)ctx, lba, count, phys);
}
static int32_t ahci_op_flush(void *ctx) { return ahci_flush((uint32_t)(uintptr_t)ctx); }

static const struct blk_ops g_ahci_ops = {ahci_op_read, ahci_op_write, ahci_op_flush};

void ahci_register_all(void) {
  for (uint32_t i = 0; i < ahci_disk_count(); i++) {
    uint64_t sectors = 0;
    char model[48] = {0};
    if (ahci_disk_info(i, &sectors, model) != 0) continue;
    blk_register(BLK_AHCI, model, BLK_SECTOR, sectors, 128, 0, &g_ahci_ops, (void *)(uintptr_t)i);
  }
}
