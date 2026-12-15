#include "arch.h"
#include "console.h"
#include "fbcon.h"
#include "ksyms.h"
#include "proc.h"
#include "smp.h"
#include "trapframe.h"
#include "x86.h"

extern const struct ksym g_ksyms[];
extern const unsigned g_ksyms_count;

#define KERNEL_TEXT 0xffffffff80000000ULL

const char *ksym_lookup(uint64_t addr, uint64_t *offset) {
  unsigned n = *(volatile const unsigned *)&g_ksyms_count;
  if (n == 0 || addr < g_ksyms[0].addr) return 0;
  unsigned lo = 0, hi = n;
  while (hi - lo > 1) {
    unsigned mid = (lo + hi) / 2;
    if (g_ksyms[mid].addr <= addr) lo = mid;
    else hi = mid;
  }
  /* past the last function: not kernel code */
  if (lo == n - 1 && addr - g_ksyms[lo].addr > 0x10000) return 0;
  *offset = addr - g_ksyms[lo].addr;
  return g_ksyms[lo].name;
}

static void print_addr(const char *prefix, uint64_t addr) {
  uint64_t off = 0;
  const char *name = addr >= KERNEL_TEXT ? ksym_lookup(addr, &off) : 0;
  if (name) kprintf("%s%p  %s+0x%lx\n", prefix, (void *)addr, name, off);
  else kprintf("%s%p\n", prefix, (void *)addr);
}

void backtrace(uint64_t rbp, uint64_t rip, uint64_t rsp) {
  kprintf("Ślad stosu (najnowsze wywołanie na górze):\n");
  if (rip) print_addr("  -> ", rip);
  /* a fault before the function set up its frame (or in a leaf without
     one): its caller's return address is still on top of the stack */
  if (rip && rsp >= KERNEL_TEXT - (1ULL << 46) && !(rsp & 7)) {
    uint64_t top = *(uint64_t *)rsp;
    uint64_t off;
    bool rbp_ok = rbp >= rsp && rbp - rsp < 0x10000 && !(rbp & 7);
    uint64_t framed = rbp_ok ? *(uint64_t *)(rbp + 8) : 0;
    if (top >= KERNEL_TEXT && top != framed && ksym_lookup(top, &off)) print_addr("  ?  ", top);
  }
  /* Frames: [rbp] = caller's rbp, [rbp+8] = return address. Only walk
     upwards inside one kernel stack so a corrupted rbp cannot fault. */
  uint64_t lo = rsp ? rsp : rbp;
  for (int depth = 0; depth < 20; depth++) {
    if (rbp < KERNEL_TEXT - (1ULL << 46) || (rbp & 7) || rbp < lo || rbp - lo > 0x10000) break;
    uint64_t *frame = (uint64_t *)rbp;
    uint64_t ret = frame[1];
    if (ret < KERNEL_TEXT) break;
    print_addr("     ", ret);
    if (frame[0] <= rbp) break;
    rbp = frame[0];
  }
}

const char *panic_proc_name(void) {
  proc_t *p = proc_current();
  return p ? p->name : "?";
}

/* Plain-language explanation of an exception, written into buf. */
static void explain(char *buf, size_t max, const struct trapframe *tf, bool user) {
  uint64_t cr2 = read_cr2();
  switch (tf->vec) {
  case 14: {
    const char *op = (tf->err & 16) ? "wykonanie kodu spod adresu" : (tf->err & 2) ? "zapis pod adres" : "odczyt z adresu";
    const char *why = (tf->err & 1) ? (tf->err & 16) ? "strona bez prawa wykonania"
                                    : (tf->err & 2) ? "strona tylko do odczytu"
                                    : (tf->err & 4) ? "strona jądra" : "naruszenie uprawnień"
                                    : "adres niezmapowany";
    const char *hint = cr2 < 0x1000 ? " - prawie na pewno wskaźnik NULL"
                     : (cr2 >> 47) != 0 && (cr2 >> 47) != 0x1FFFF ? " - adres niekanoniczny (zepsuty wskaźnik)"
                     : "";
    ksnprintf(buf, max, "%s %p: %s%s%s", op, (void *)cr2, why, hint,
              (tf->err & 8) ? " (zarezerwowany bit w tablicy stron!)" : "");
    break;
  }
  case 13:
    if (tf->err)
      ksnprintf(buf, max, "naruszenie ochrony, selektor 0x%lx%s", tf->err, (tf->err & 2) ? " (wpis IDT)" : "");
    else
      ksnprintf(buf, max, "naruszenie ochrony: zły adres (niekanoniczny), uprzywilejowana instrukcja lub zły segment");
    break;
  case 6: ksnprintf(buf, max, "nieprawidłowa instrukcja (ud2 = celowy błąd/unreachable, albo kod nadpisany)"); break;
  case 0: ksnprintf(buf, max, "dzielenie przez zero"); break;
  case 8: ksnprintf(buf, max, "podwójny błąd - zwykle przepełniony stos jądra"); break;
  case 12: ksnprintf(buf, max, "błąd stosu - przepełnienie lub zły rsp"); break;
  case 18: ksnprintf(buf, max, "machine check - błąd sprzętu (RAM, CPU, magistrala)"); break;
  case 19: ksnprintf(buf, max, "błąd SIMD/SSE (np. dzielenie przez zero na liczbach zmiennoprzecinkowych)"); break;
  case 17: ksnprintf(buf, max, "niewyrównany dostęp do pamięci"); break;
  case 3: ksnprintf(buf, max, "breakpoint (int3)"); break;
  default: ksnprintf(buf, max, "%s", user ? "wyjątek procesora w programie" : "wyjątek procesora w jądrze"); break;
  }
}

static void regs(const struct trapframe *tf) {
  kprintf("Rejestry:\n");
  kprintf("  rip=%p  rsp=%p  rflags=%lx  cs=%lx  ss=%lx\n", (void *)tf->rip, (void *)tf->rsp, tf->rflags, tf->cs, tf->ss);
  kprintf("  rax=%p  rbx=%p  rcx=%p  rdx=%p\n", (void *)tf->rax, (void *)tf->rbx, (void *)tf->rcx, (void *)tf->rdx);
  kprintf("  rsi=%p  rdi=%p  rbp=%p  r8 =%p\n", (void *)tf->rsi, (void *)tf->rdi, (void *)tf->rbp, (void *)tf->r8);
  kprintf("  r9 =%p  r10=%p  r11=%p  r12=%p\n", (void *)tf->r9, (void *)tf->r10, (void *)tf->r11, (void *)tf->r12);
  kprintf("  r13=%p  r14=%p  r15=%p  err=%lx\n", (void *)tf->r13, (void *)tf->r14, (void *)tf->r15, tf->err);
  uint64_t cr0, cr3, cr4;
  __asm__ volatile("mov %%cr0, %0" : "=r"(cr0));
  __asm__ volatile("mov %%cr3, %0" : "=r"(cr3));
  __asm__ volatile("mov %%cr4, %0" : "=r"(cr4));
  kprintf("  cr0=%lx  cr2=%p  cr3=%p  cr4=%lx\n", cr0, (void *)read_cr2(), (void *)cr3, cr4);
}

void crash_kernel(const struct trapframe *tf, const char *name) {
  panic_begin();
  char why[200];
  explain(why, sizeof(why), tf, false);
  proc_t *p = proc_current();
  kprintf("Wyjątek: %s (#%lu) w kodzie jądra\n", name, tf->vec);
  kprintf("Co się stało: %s\n", why);
  uint64_t off = 0;
  const char *fn = ksym_lookup(tf->rip, &off);
  kprintf("Gdzie: %s+0x%lx  (CPU %u, w kontekście procesu %s pid=%d%s)\n", fn ? fn : "?", off, cpu_index(),
          p ? p->name : "?", p ? p->pid : -1, p && p->kthread ? ", wątek jądra" : "");
  regs(tf);
  backtrace(tf->rbp, tf->rip, tf->rsp);
  panic_end();
}

static const char *exit_meaning(int code) {
  switch (code) {
  case 101: return "panic w programie (Rust)";
  case 1: return "błąd zgłoszony przez program";
  default: return "zakończony z błędem";
  }
}

void crash_process(proc_t *p, const struct trapframe *tf, const char *name, int code) {
  static char box[3072];
  static char tail[1400];
  char why[200];
  size_t n;
  klog_tail(tail, sizeof(tail), 7);
  if (tf) {
    explain(why, sizeof(why), tf, true);
    kprintf("[crash] %s pid=%d: %s - %s\n", p->name, p->pid, name, why);
    kprintf("[crash]   rip=%p rsp=%p rbp=%p err=%lx cr2=%p\n", (void *)tf->rip, (void *)tf->rsp,
            (void *)tf->rbp, tf->err, (void *)read_cr2());
    kprintf("[crash]   rax=%p rbx=%p rcx=%p rdx=%p rsi=%p rdi=%p\n", (void *)tf->rax, (void *)tf->rbx,
            (void *)tf->rcx, (void *)tf->rdx, (void *)tf->rsi, (void *)tf->rdi);
    n = ksnprintf(box, sizeof(box),
                  "Program się wywalił: %s (pid %d, CPU %u)\n"
                  "Błąd: %s - %s\n"
                  "rip=%p rsp=%p (adres w pliku %s.elf)\n\n"
                  "Ostatnie wpisy logu:\n%s\n\n"
                  "Pełny log: Ctrl+Alt+F1, a potem polecenie: dmesg",
                  p->name, p->pid, cpu_index(), name, why, (void *)tf->rip, (void *)tf->rsp, p->name, tail);
  } else {
    kprintf("[crash] %s pid=%d zakończył się z kodem %d (%s)\n", p->name, p->pid, code, exit_meaning(code));
    n = ksnprintf(box, sizeof(box),
                  "Program zakończył się błędem: %s (pid %d), kod %d - %s\n\n"
                  "Ostatnie wpisy logu:\n%s\n\n"
                  "Pełny log: Ctrl+Alt+F1, a potem polecenie: dmesg",
                  p->name, p->pid, code, exit_meaning(code), tail);
  }
  (void)n;
  fbcon_box(box);
}
