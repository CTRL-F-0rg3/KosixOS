#include "dev/acpi.h"
#include "console.h"
#include "fbcon.h"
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

#define SLP_TYP_MASK (7u << 10)
#define SLP_EN (1u << 13)
#define WAK_STS (1u << 15)
#define FADT_HW_REDUCED (1u << 20)
#define SLEEP_CONTROL_SLP_EN 0x20
#define GAS_SYSTEM_MEMORY 0
#define GAS_SYSTEM_IO 1

struct acpi_state {
  bool ready;
  uint32_t pm1a_evt;
  uint32_t pm1b_evt;
  uint32_t pm1a_cnt;
  uint32_t pm1b_cnt;
  bool hw_reduced;
  uint8_t sleep_ctl_space;
  uint64_t sleep_ctl_addr;
  uint32_t smi_cmd;
  uint8_t acpi_enable;
  uint16_t slp_typa;
  uint16_t slp_typb;
  bool has_s5;
  bool reset_supported;
  uint8_t reset_space;
  uint64_t reset_addr;
  uint8_t reset_value;
  const uint8_t *rsdp;
  uint32_t pm_tmr_port;
  bool pm_tmr_32;
  uint16_t boot_arch;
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

static uint8_t aml_byte_value(const uint8_t *aml, uint32_t *p) {
  uint8_t op = aml[*p];
  (*p)++;
  if (op == 0x0A) return aml[(*p)++];
  if (op == 0xFF) return 0xFF;
  return op;
}

static bool parse_s5(const uint8_t *table) {
  uint32_t len = rd32(table, 4);
  for (uint32_t i = 38; i + 12 < len; i++) {
    if (memcmp(table + i, "_S5_", 4) != 0 || table[i + 4] != 0x12) continue;
    bool named = table[i - 1] == 0x08 || (table[i - 2] == 0x08 && table[i - 1] == '\\');
    if (!named) continue;
    uint32_t p = i + 5;
    p += ((table[p] & 0xC0) >> 6) + 2;
    g_acpi.slp_typa = (uint16_t)((aml_byte_value(table, &p) & 7u) << 10);
    g_acpi.slp_typb = (uint16_t)((aml_byte_value(table, &p) & 7u) << 10);
    g_acpi.has_s5 = true;
    return true;
  }
  return false;
}

static uint32_t io_register(const uint8_t *fadt, uint32_t flen, size_t legacy, size_t extended) {
  uint32_t port = rd32(fadt, legacy);
  if (port != 0 || flen < extended + 12) return port;
  if (fadt[extended] != GAS_SYSTEM_IO) return 0;
  return (uint32_t)rd64(fadt, extended + 4);
}

static void find_s5(const uint8_t *dsdt) {
  if (dsdt != NULL && parse_s5(dsdt)) return;
  for (unsigned n = 0;; n++) {
    const uint8_t *ssdt = acpi_table_nth("SSDT", n);
    if (ssdt == NULL || parse_s5(ssdt)) return;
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
  g_acpi.pm1a_evt = io_register(fadt, flen, 56, 148);
  g_acpi.pm1b_evt = io_register(fadt, flen, 60, 160);
  g_acpi.pm1a_cnt = io_register(fadt, flen, 64, 172);
  g_acpi.pm1b_cnt = io_register(fadt, flen, 68, 184);
  g_acpi.rsdp = rsdp;
  if (flen >= 116) g_acpi.hw_reduced = (rd32(fadt, 112) & FADT_HW_REDUCED) != 0;
  if (flen >= 256) {
    g_acpi.sleep_ctl_space = fadt[244];
    g_acpi.sleep_ctl_addr = rd64(fadt, 248);
  }
  g_acpi.pm_tmr_port = rd32(fadt, 76);
  if (flen >= 112) g_acpi.pm_tmr_32 = (rd32(fadt, 112) & (1u << 8)) != 0;
  if (flen >= 111) g_acpi.boot_arch = (uint16_t)(fadt[109] | (fadt[110] << 8));
  if (g_acpi.pm_tmr_port == 0 && flen >= 220 && fadt[208] == 1) g_acpi.pm_tmr_port = (uint32_t)rd64(fadt, 212);
  if (flen >= 129) {
    g_acpi.reset_supported = (rd32(fadt, 112) & (1u << 10)) != 0;
    g_acpi.reset_space = fadt[116];
    g_acpi.reset_addr = rd64(fadt, 120);
    g_acpi.reset_value = fadt[128];
  }
  uint64_t dsdt_phys = (flen >= 148 && rd64(fadt, 140) != 0) ? rd64(fadt, 140) : rd32(fadt, 40);
  g_acpi.ready = true;
  find_s5(map_table(dsdt_phys));
  kprintf("[acpi] pm1a_cnt=%x pm1b_cnt=%x s5=%s (typ %u/%u)%s reset=%s\n", g_acpi.pm1a_cnt, g_acpi.pm1b_cnt,
          g_acpi.has_s5 ? "tak" : "nie", g_acpi.slp_typa >> 10, g_acpi.slp_typb >> 10,
          g_acpi.hw_reduced ? " hw-reduced" : "", g_acpi.reset_supported ? "tak" : "nie");
  return true;
}

const uint8_t *acpi_table(const char *sig) {
  if (g_acpi.rsdp == NULL) return NULL;
  return find_table(g_acpi.rsdp, sig);
}

/* n-th table with signature `sig`; "DSDT" comes from the FADT. */
const uint8_t *acpi_table_nth(const char *sig, unsigned n) {
  const uint8_t *rsdp = g_acpi.rsdp;
  if (rsdp == NULL) return NULL;
  if (memcmp(sig, "DSDT", 4) == 0) {
    const uint8_t *fadt = find_table(rsdp, "FACP");
    if (fadt == NULL || n != 0) return NULL;
    uint32_t flen = rd32(fadt, 4);
    uint64_t dsdt_phys = (flen >= 148 && rd64(fadt, 140) != 0) ? rd64(fadt, 140) : rd32(fadt, 40);
    return map_table(dsdt_phys);
  }
  bool xsdt = rsdp[15] >= 2 && rd64(rsdp, 24) != 0;
  const uint8_t *root = map_table(xsdt ? rd64(rsdp, 24) : rd32(rsdp, 16));
  if (root == NULL) return NULL;
  uint32_t len = rd32(root, 4);
  size_t entry = xsdt ? 8 : 4;
  for (size_t off = 36; off + entry <= len; off += entry) {
    uint64_t phys = xsdt ? rd64(root, off) : rd32(root, off);
    const uint8_t *hdr = vmm_map_mmio(phys, 36);
    if (hdr == NULL || memcmp(hdr, sig, 4) != 0) continue;
    if (n-- == 0) return map_table(phys);
  }
  return NULL;
}

uint32_t acpi_pm_timer_port(void) { return g_acpi.pm_tmr_port; }
bool acpi_pm_timer_32bit(void) { return g_acpi.pm_tmr_32; }

/* FADT IAPC_BOOT_ARCH bit 1: firmware says an i8042 is present. Older
 * tables (or revision 1) leave it 0, so treat "no flags at all" as unknown. */
bool acpi_may_have_8042(void) { return g_acpi.boot_arch == 0 || (g_acpi.boot_arch & 2) != 0; }

static void enable_acpi_mode(void) {
  if (g_acpi.smi_cmd == 0 || g_acpi.acpi_enable == 0 || (inw((uint16_t)g_acpi.pm1a_cnt) & 1) != 0) return;
  outb((uint16_t)g_acpi.smi_cmd, g_acpi.acpi_enable);
  for (int i = 0; i < 3000 && (inw((uint16_t)g_acpi.pm1a_cnt) & 1) == 0; i++) io_wait();
}

static void enter_sleep(uint32_t cnt_port, uint32_t evt_port, uint16_t slp_typ) {
  if (cnt_port == 0) return;
  if (evt_port != 0) outw((uint16_t)evt_port, WAK_STS);
  uint16_t cnt = (uint16_t)((inw((uint16_t)cnt_port) & ~(SLP_TYP_MASK | SLP_EN)) | slp_typ);
  outw((uint16_t)cnt_port, cnt);
  outw((uint16_t)cnt_port, (uint16_t)(cnt | SLP_EN));
}

static void sleep_control_s5(void) {
  uint8_t value = (uint8_t)(((g_acpi.slp_typa >> 10) << 2) | SLEEP_CONTROL_SLP_EN);
  if (g_acpi.sleep_ctl_space == GAS_SYSTEM_IO) {
    outb((uint16_t)g_acpi.sleep_ctl_addr, value);
  } else if (g_acpi.sleep_ctl_space == GAS_SYSTEM_MEMORY) {
    volatile uint8_t *reg = vmm_map_mmio(g_acpi.sleep_ctl_addr, 1);
    if (reg != NULL) *reg = value;
  }
}

static void report_poweroff_failure(const char *reason) {
  char text[400];
  ksnprintf(text, sizeof(text),
            "Nie udało się wyłączyć komputera: %s\n"
            "PM1a_CNT=%x PM1b_CNT=%x PM1a_EVT=%x SLP_TYP=%u/%u hw-reduced=%s\n\n"
            "Zrób zdjęcie tej ramki i przytrzymaj przycisk zasilania.",
            reason, g_acpi.pm1a_cnt, g_acpi.pm1b_cnt, g_acpi.pm1a_evt, g_acpi.slp_typa >> 10, g_acpi.slp_typb >> 10,
            g_acpi.hw_reduced ? "tak" : "nie");
  kprintf("[acpi] %s\n", text);
  fbcon_box(text);
}

void acpi_poweroff(void) {
  __asm__ volatile("cli");
  if (g_acpi.ready && g_acpi.has_s5) {
    if (g_acpi.hw_reduced && g_acpi.sleep_ctl_addr != 0) {
      sleep_control_s5();
    } else if (g_acpi.pm1a_cnt != 0) {
      enable_acpi_mode();
      enter_sleep(g_acpi.pm1a_cnt, g_acpi.pm1a_evt, g_acpi.slp_typa);
      enter_sleep(g_acpi.pm1b_cnt, g_acpi.pm1b_evt, g_acpi.slp_typb);
    }
    for (int i = 0; i < 1000000; i++) io_wait();
    report_poweroff_failure("firmware zignorował polecenie S5");
  } else {
    report_poweroff_failure("brak pakietu _S5 w tablicach ACPI");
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
