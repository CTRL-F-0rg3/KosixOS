#include "dev/acpi.h"
#include "console.h"
#include "kstring.h"
#include "limine.h"
#include "mm/vmm.h"
#include "x86.h"
#include <stddef.h>
#include <stdint.h>

__attribute__((used, section(".limine_requests")))
static volatile struct limine_rsdp_request g_rsdp_req = {
    .id = LIMINE_RSDP_REQUEST_ID,
    .revision = 0,
};

struct acpi_state {
  bool ready;
  uint32_t pm1a_cnt;
  uint32_t pm1b_cnt;
  uint32_t smi_cmd;
  uint8_t acpi_enable;
  uint16_t slp_typa;
  uint16_t slp_typb;
  bool has_s5;
  bool reset_supported;
  uint8_t reset_space;
  uint64_t reset_addr;
  uint8_t reset_value;
};

static struct acpi_state g_acpi;

static const uint8_t *map_table(uint64_t phys) {
  const uint8_t *hdr = vmm_map_mmio(phys, 36);
  if (hdr == NULL) return NULL;
  uint32_t len = *(const uint32_t *)(hdr + 4);
  if (len < 36 || len > (16u << 20)) return NULL;
  return vmm_map_mmio(phys, len);
}

static uint32_t rd32(const uint8_t *p, size_t off) {
  uint32_t v;
  memcpy(&v, p + off, sizeof(v));
  return v;
}

static uint64_t rd64(const uint8_t *p, size_t off) {
  uint64_t v;
  memcpy(&v, p + off, sizeof(v));
  return v;
}

static const uint8_t *find_table(const uint8_t *rsdp, const char *sig) {
  uint8_t revision = rsdp[15];
  bool xsdt = revision >= 2 && rd64(rsdp, 24) != 0;
  const uint8_t *root = map_table(xsdt ? rd64(rsdp, 24) : rd32(rsdp, 16));
  if (root == NULL) return NULL;
  uint32_t len = rd32(root, 4);
  size_t entry = xsdt ? 8 : 4;
  for (size_t off = 36; off + entry <= len; off += entry) {
    uint64_t phys = xsdt ? rd64(root, off) : rd32(root, off);
    const uint8_t *t = map_table(phys);
    if (t != NULL && memcmp(t, sig, 4) == 0) return t;
  }
  return NULL;
}

static void parse_s5(const uint8_t *dsdt) {
  uint32_t len = rd32(dsdt, 4);
  for (uint32_t i = 36; i + 8 < len; i++) {
    if (memcmp(dsdt + i, "_S5_", 4) != 0 || dsdt[i + 4] != 0x12) continue;
    if (!(dsdt[i - 1] == 0x08 || (dsdt[i - 2] == 0x08 && dsdt[i - 1] == '\\'))) continue;
    uint32_t p = i + 5;
    p += ((dsdt[p] & 0xC0) >> 6) + 2;
    if (dsdt[p] == 0x0A) p++;
    g_acpi.slp_typa = (uint16_t)(dsdt[p] << 10);
    p++;
    if (dsdt[p] == 0x0A) p++;
    g_acpi.slp_typb = (uint16_t)(dsdt[p] << 10);
    g_acpi.has_s5 = true;
    return;
  }
}

bool acpi_init(void) {
  if (g_rsdp_req.response == NULL || g_rsdp_req.response->address == 0) return false;
  uint64_t addr = (uint64_t)g_rsdp_req.response->address;
  uint64_t hhdm = (uint64_t)phys_to_virt(0);
  uint64_t phys = addr >= hhdm ? addr - hhdm : addr;
  const uint8_t *rsdp = vmm_map_mmio(phys, 36);
  if (rsdp == NULL || memcmp(rsdp, "RSD PTR ", 8) != 0) return false;
  const uint8_t *fadt = find_table(rsdp, "FACP");
  if (fadt == NULL) return false;
  uint32_t flen = rd32(fadt, 4);
  g_acpi.smi_cmd = rd32(fadt, 48);
  g_acpi.acpi_enable = fadt[52];
  g_acpi.pm1a_cnt = rd32(fadt, 64);
  g_acpi.pm1b_cnt = rd32(fadt, 68);
  if (flen >= 129) {
    g_acpi.reset_supported = (rd32(fadt, 112) & (1u << 10)) != 0;
    g_acpi.reset_space = fadt[116];
    g_acpi.reset_addr = rd64(fadt, 120);
    g_acpi.reset_value = fadt[128];
  }
  uint64_t dsdt_phys = (flen >= 148 && rd64(fadt, 140) != 0) ? rd64(fadt, 140) : rd32(fadt, 40);
  const uint8_t *dsdt = map_table(dsdt_phys);
  if (dsdt != NULL) parse_s5(dsdt);
  g_acpi.ready = true;
  kprintf("[acpi] pm1a=%x s5=%s reset=%s\n", g_acpi.pm1a_cnt, g_acpi.has_s5 ? "tak" : "nie", g_acpi.reset_supported ? "tak" : "nie");
  return true;
}

void acpi_poweroff(void) {
  __asm__ volatile("cli");
  if (g_acpi.ready && g_acpi.has_s5 && g_acpi.pm1a_cnt != 0) {
    if (g_acpi.smi_cmd != 0 && g_acpi.acpi_enable != 0 && (inw((uint16_t)g_acpi.pm1a_cnt) & 1) == 0) {
      outb((uint16_t)g_acpi.smi_cmd, g_acpi.acpi_enable);
      for (int i = 0; i < 300 && (inw((uint16_t)g_acpi.pm1a_cnt) & 1) == 0; i++) io_wait();
    }
    outw((uint16_t)g_acpi.pm1a_cnt, (uint16_t)(g_acpi.slp_typa | (1u << 13)));
    if (g_acpi.pm1b_cnt != 0) outw((uint16_t)g_acpi.pm1b_cnt, (uint16_t)(g_acpi.slp_typb | (1u << 13)));
  }
  outw(0x604, 0x2000);
  outw(0xB004, 0x2000);
  for (;;) __asm__ volatile("hlt");
}

void acpi_reboot(void) {
  __asm__ volatile("cli");
  if (g_acpi.ready && g_acpi.reset_supported) {
    if (g_acpi.reset_space == 1) {
      outb((uint16_t)g_acpi.reset_addr, g_acpi.reset_value);
    } else if (g_acpi.reset_space == 0) {
      volatile uint8_t *reg = vmm_map_mmio(g_acpi.reset_addr, 1);
      if (reg != NULL) *reg = g_acpi.reset_value;
    }
  }
  for (int i = 0; i < 100000 && (inb(0x64) & 2) != 0; i++) io_wait();
  outb(0x64, 0xFE);
  struct __attribute__((packed)) {
    uint16_t limit;
    uint64_t base;
  } null_idt = {0, 0};
  __asm__ volatile("lidt %0; int3" : : "m"(null_idt));
  for (;;) __asm__ volatile("hlt");
}
