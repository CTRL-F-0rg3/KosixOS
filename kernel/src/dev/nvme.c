/*
 * NVMe driver: one admin queue pair and one I/O queue pair per controller,
 * fully polled (no interrupts), namespace 1 exposed through the block layer.
 *
 * Intel laptops shipped with "Intel RST / VMD" hide the NVMe drive behind a
 * VMD controller; that mode is detected and reported, switching the firmware
 * storage option to AHCI/NVMe exposes the drive normally.
 */
#include "arch.h"
#include "console.h"
#include "dev/blk.h"
#include "dev/pci.h"
#include "kstring.h"
#include "mm/vmm.h"
#include "pmm.h"
#include "x86.h"

#define NVME_MAX 4
#define ADMIN_DEPTH 32
#define IO_DEPTH 64
#define CMD_TIMEOUT_US 5000000ULL

#define REG_CAP 0x00
#define REG_VS 0x08
#define REG_CC 0x14
#define REG_CSTS 0x1C
#define REG_AQA 0x24
#define REG_ASQ 0x28
#define REG_ACQ 0x30

#define CC_EN (1U << 0)
#define CC_IOSQES (6U << 16)
#define CC_IOCQES (4U << 20)
#define CSTS_RDY (1U << 0)
#define CSTS_CFS (1U << 1)

#define OP_ADMIN_CREATE_SQ 0x01
#define OP_ADMIN_CREATE_CQ 0x05
#define OP_ADMIN_IDENTIFY 0x06
#define OP_FLUSH 0x00
#define OP_WRITE 0x01
#define OP_READ 0x02

struct nvme_cmd {
  uint32_t cdw0;
  uint32_t nsid;
  uint64_t rsvd;
  uint64_t mptr;
  uint64_t prp1;
  uint64_t prp2;
  uint32_t cdw10, cdw11, cdw12, cdw13, cdw14, cdw15;
};

struct nvme_cpl {
  uint32_t dw0;
  uint32_t dw1;
  uint16_t sq_head;
  uint16_t sq_id;
  uint16_t cid;
  uint16_t status;
};

struct queue {
  volatile struct nvme_cmd *sq;
  volatile struct nvme_cpl *cq;
  uint64_t sq_phys;
  uint64_t cq_phys;
  uint16_t depth;
  uint16_t sq_tail;
  uint16_t cq_head;
  uint16_t phase;
  uint16_t id;
  uint16_t next_cid;
};

struct nvme {
  volatile uint8_t *regs;
  uint32_t dstrd;
  struct queue admin;
  struct queue io;
  uint32_t nsid;
  uint32_t lba_size;
  uint64_t blocks;
  uint32_t max_blocks;
  uint64_t prp_list;
  char model[48];
};

static struct nvme g_ctrl[NVME_MAX];
static unsigned g_count;

static uint32_t rd32(struct nvme *c, uint32_t off) { return *(volatile uint32_t *)(c->regs + off); }
static void wr32(struct nvme *c, uint32_t off, uint32_t v) { *(volatile uint32_t *)(c->regs + off) = v; }
static uint64_t rd64(struct nvme *c, uint32_t off) { return (uint64_t)rd32(c, off) | ((uint64_t)rd32(c, off + 4) << 32); }
static void wr64(struct nvme *c, uint32_t off, uint64_t v) {
  wr32(c, off, (uint32_t)v);
  wr32(c, off + 4, (uint32_t)(v >> 32));
}

static void sq_doorbell(struct nvme *c, struct queue *q) {
  wr32(c, 0x1000 + (2U * q->id) * (4U << c->dstrd), q->sq_tail);
}

static void cq_doorbell(struct nvme *c, struct queue *q) {
  wr32(c, 0x1000 + (2U * q->id + 1U) * (4U << c->dstrd), q->cq_head);
}

static bool queue_alloc(struct queue *q, uint16_t id, uint16_t depth) {
  q->sq_phys = pmm_alloc_pages_zeroed(1);
  q->cq_phys = pmm_alloc_pages_zeroed(1);
  if (q->sq_phys == 0 || q->cq_phys == 0) return false;
  q->sq = phys_to_virt(q->sq_phys);
  q->cq = phys_to_virt(q->cq_phys);
  q->depth = depth;
  q->sq_tail = 0;
  q->cq_head = 0;
  q->phase = 1;
  q->id = id;
  q->next_cid = 1;
  return true;
}

/* Submits one command and polls for its completion. Returns the NVMe status
   field (0 = success) or -1 on timeout. */
static int submit(struct nvme *c, struct queue *q, struct nvme_cmd *cmd, uint32_t *dw0) {
  uint16_t cid = q->next_cid++;
  if (q->next_cid == 0) q->next_cid = 1;
  cmd->cdw0 = (cmd->cdw0 & 0xFFFFU) | ((uint32_t)cid << 16);
  q->sq[q->sq_tail] = *cmd;
  q->sq_tail = (uint16_t)((q->sq_tail + 1) % q->depth);
  __asm__ volatile("mfence" ::: "memory");
  sq_doorbell(c, q);

  uint64_t deadline = tsc_hz() ? tsc_read() + tsc_hz() / 1000000ULL * CMD_TIMEOUT_US : 0;
  uint64_t spins = 0;
  for (;;) {
    volatile struct nvme_cpl *e = &q->cq[q->cq_head];
    uint16_t status = e->status;
    if ((status & 1U) == q->phase) {
      uint16_t got = e->cid;
      uint32_t d0 = e->dw0;
      if (++q->cq_head == q->depth) {
        q->cq_head = 0;
        q->phase ^= 1U;
      }
      cq_doorbell(c, q);
      if (got != cid) continue;
      if (dw0) *dw0 = d0;
      return (status >> 1) & 0x7FFF;
    }
    if (deadline ? tsc_read() > deadline : ++spins > 200000000ULL) return -1;
    cpu_relax();
  }
}

static bool wait_ready(struct nvme *c, bool ready, uint64_t cap) {
  uint64_t timeout_ms = ((cap >> 24) & 0xFF) * 500ULL;
  if (timeout_ms == 0) timeout_ms = 500;
  for (uint64_t ms = 0; ms <= timeout_ms; ms++) {
    uint32_t st = rd32(c, REG_CSTS);
    if (st & CSTS_CFS) return false;
    if (((st & CSTS_RDY) != 0) == ready) return true;
    mdelay(1);
  }
  return false;
}

static void copy_model(char *dst, const uint8_t *src, size_t n) {
  size_t len = n;
  while (len > 0 && (src[len - 1] == ' ' || src[len - 1] == 0)) len--;
  size_t start = 0;
  while (start < len && src[start] == ' ') start++;
  size_t out = 0;
  for (size_t i = start; i < len && out + 1 < 48; i++) dst[out++] = (char)src[i];
  dst[out] = 0;
}

/* PRP1 points at the first page, PRP2 at the second page or at a PRP list
   that describes the rest of the (physically contiguous) buffer. */
static void build_prps(struct nvme *c, struct nvme_cmd *cmd, uint64_t phys, uint64_t bytes) {
  cmd->prp1 = phys;
  uint64_t first = 4096 - (phys & 4095);
  if (bytes <= first) {
    cmd->prp2 = 0;
    return;
  }
  uint64_t next = (phys + first);
  uint64_t rest = bytes - first;
  if (rest <= 4096) {
    cmd->prp2 = next;
    return;
  }
  uint64_t *list = phys_to_virt(c->prp_list);
  unsigned n = 0;
  for (uint64_t off = 0; off < rest && n < 512; off += 4096) list[n++] = next + off;
  cmd->prp2 = c->prp_list;
}

static int32_t nvme_rw(void *ctx, uint8_t op, uint64_t lba, uint32_t count, uint64_t phys) {
  struct nvme *c = ctx;
  struct nvme_cmd cmd = {0};
  cmd.cdw0 = op;
  cmd.nsid = c->nsid;
  build_prps(c, &cmd, phys, (uint64_t)count * c->lba_size);
  cmd.cdw10 = (uint32_t)lba;
  cmd.cdw11 = (uint32_t)(lba >> 32);
  cmd.cdw12 = (count - 1) & 0xFFFF;
  return submit(c, &c->io, &cmd, NULL) == 0 ? 0 : -1;
}

static int32_t op_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return nvme_rw(ctx, OP_READ, lba, count, phys);
}

static int32_t op_write(void *ctx, uint64_t lba, uint32_t count, uint64_t phys) {
  return nvme_rw(ctx, OP_WRITE, lba, count, phys);
}

static int32_t op_flush(void *ctx) {
  struct nvme *c = ctx;
  struct nvme_cmd cmd = {0};
  cmd.cdw0 = OP_FLUSH;
  cmd.nsid = c->nsid;
  return submit(c, &c->io, &cmd, NULL) == 0 ? 0 : -1;
}

static const struct blk_ops g_ops = {op_read, op_write, op_flush};

static bool identify(struct nvme *c, uint32_t cns, uint32_t nsid, uint64_t buf) {
  struct nvme_cmd cmd = {0};
  cmd.cdw0 = OP_ADMIN_IDENTIFY;
  cmd.nsid = nsid;
  cmd.prp1 = buf;
  cmd.cdw10 = cns;
  return submit(c, &c->admin, &cmd, NULL) == 0;
}

static bool controller_init(struct nvme *c, const pci_dev_t *pdev) {
  uint64_t bar = pci_bar(pdev, 0);
  if (bar == 0) return false;
  uint32_t cmdreg = pci_read32(pdev->bus, pdev->slot, pdev->func, 4);
  /* memory space + bus master, legacy INTx off: the driver polls */
  pci_write32(pdev->bus, pdev->slot, pdev->func, 4, (cmdreg | 0x6U | (1U << 10)) & ~1U);
  c->regs = vmm_map_mmio(bar, 0x4000);
  if (c->regs == NULL) return false;

  uint64_t cap = rd64(c, REG_CAP);
  c->dstrd = (uint32_t)((cap >> 32) & 0xF);
  uint32_t mqes = (uint32_t)(cap & 0xFFFF) + 1;
  if (((cap >> 37) & 1) == 0) return false; /* no NVM command set */
  if (((cap >> 48) & 0xF) != 0) return false; /* needs pages > 4 KiB */

  wr32(c, REG_CC, rd32(c, REG_CC) & ~CC_EN);
  if (!wait_ready(c, false, cap)) return false;

  uint16_t adepth = mqes < ADMIN_DEPTH ? (uint16_t)mqes : ADMIN_DEPTH;
  if (!queue_alloc(&c->admin, 0, adepth)) return false;
  wr32(c, REG_AQA, ((uint32_t)(adepth - 1) << 16) | (adepth - 1));
  wr64(c, REG_ASQ, c->admin.sq_phys);
  wr64(c, REG_ACQ, c->admin.cq_phys);
  wr32(c, REG_CC, CC_EN | CC_IOSQES | CC_IOCQES);
  if (!wait_ready(c, true, cap)) return false;

  uint64_t buf = pmm_alloc_pages_zeroed(1);
  c->prp_list = pmm_alloc_pages_zeroed(1);
  if (buf == 0 || c->prp_list == 0) return false;
  uint8_t *id = phys_to_virt(buf);
  if (!identify(c, 1, 0, buf)) return false;
  copy_model(c->model, id + 24, 40);
  uint8_t mdts = id[77];

  /* First active namespace. */
  memset(id, 0, 4096);
  c->nsid = 1;
  if (identify(c, 2, 0, buf)) {
    uint32_t first;
    memcpy(&first, id, 4);
    if (first != 0) c->nsid = first;
  }
  memset(id, 0, 4096);
  if (!identify(c, 0, c->nsid, buf)) return false;
  memcpy(&c->blocks, id, 8);
  uint8_t flbas = id[26] & 0xF;
  uint32_t lbaf;
  memcpy(&lbaf, id + 128 + 4 * flbas, 4);
  uint32_t lbads = (lbaf >> 16) & 0xFF;
  if (lbads < 9 || lbads > 12 || c->blocks == 0) return false;
  c->lba_size = 1U << lbads;
  pmm_free_page(buf);

  /* Transfer limit: MDTS (in minimum pages) and what one PRP list can hold. */
  uint64_t max_bytes = 512ULL * 4096ULL;
  if (mdts != 0 && mdts < 20) {
    uint64_t m = 4096ULL << mdts;
    if (m < max_bytes) max_bytes = m;
  }
  c->max_blocks = (uint32_t)(max_bytes / c->lba_size);
  if (c->max_blocks > 0x10000) c->max_blocks = 0x10000;

  uint16_t depth = mqes < IO_DEPTH ? (uint16_t)mqes : IO_DEPTH;
  if (!queue_alloc(&c->io, 1, depth)) return false;
  struct nvme_cmd cmd = {0};
  cmd.cdw0 = OP_ADMIN_CREATE_CQ;
  cmd.prp1 = c->io.cq_phys;
  cmd.cdw10 = ((uint32_t)(depth - 1) << 16) | 1U;
  cmd.cdw11 = 1U; /* physically contiguous, interrupts off */
  if (submit(c, &c->admin, &cmd, NULL) != 0) return false;
  cmd = (struct nvme_cmd){0};
  cmd.cdw0 = OP_ADMIN_CREATE_SQ;
  cmd.prp1 = c->io.sq_phys;
  cmd.cdw10 = ((uint32_t)(depth - 1) << 16) | 1U;
  cmd.cdw11 = (1U << 16) | 1U; /* CQ 1, physically contiguous */
  if (submit(c, &c->admin, &cmd, NULL) != 0) return false;
  return true;
}

static bool visit(const pci_dev_t *dev, void *ctx) {
  (void)ctx;
  if (dev->vendor == 0x8086 && dev->class_code == 0x01 && (dev->subclass == 0x04 || dev->subclass == 0x00)) {
    kprintf("[nvme] %02x:%02x.%u: Intel RST/VMD (%04x) - dysk ukryty, ustaw w BIOS tryb AHCI\n", dev->bus,
            dev->slot, dev->func, dev->device);
  }
  if (dev->vendor == 0x8086 && (dev->device == 0x9A0B || dev->device == 0x467F || dev->device == 0xA77F ||
                                dev->device == 0x201D || dev->device == 0x28C0)) {
    kprintf("[nvme] %02x:%02x.%u: kontroler Intel VMD - dyski NVMe za nim nie są obsługiwane\n", dev->bus,
            dev->slot, dev->func);
  }
  if (dev->class_code != 0x01 || dev->subclass != 0x08 || dev->prog_if != 0x02) return true;
  if (g_count >= NVME_MAX) return false;
  struct nvme *c = &g_ctrl[g_count];
  memset(c, 0, sizeof(*c));
  if (!controller_init(c, dev)) {
    kprintf("[nvme] %02x:%02x.%u: inicjalizacja nieudana\n", dev->bus, dev->slot, dev->func);
    return true;
  }
  g_count++;
  blk_register(BLK_NVME, c->model, c->lba_size, c->blocks, c->max_blocks, 0, &g_ops, c);
  return true;
}

uint32_t nvme_init(void) {
  pci_enumerate(visit, NULL);
  if (g_count == 0) kprintf("[nvme] brak kontrolerów\n");
  return g_count;
}
