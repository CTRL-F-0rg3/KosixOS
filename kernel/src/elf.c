#include "elf.h"

#define PAGE 4096UL
#define USER_LIMIT 0x0000800000000000UL
#define DYN_BASE 0x0000600000000000UL

#define VMM_READ  (1u << 0)
#define VMM_WRITE (1u << 1)
#define VMM_EXEC  (1u << 2)
#define VMM_USER  (1u << 3)

extern uintptr_t hhdm_offset;
extern uintptr_t pmm_alloc_page(void);
extern int vmm_map_user(uintptr_t va, uintptr_t pa, uint32_t flags);
extern uint64_t vmm_translate(uint64_t space, uint64_t virt_addr);

static uintptr_t current_space(void) {
    uintptr_t cr3;
    asm volatile("mov %%cr3, %0" : "=r"(cr3));
    return cr3 & 0x000FFFFFFFFFF000UL;
}

static void sync_icache(void) {
#if defined(__aarch64__)
    asm volatile("dsb ish\n ic ialluis\n dsb ish\n isb" ::: "memory");
#elif defined(__riscv)
    asm volatile("fence.i" ::: "memory");
#endif
}

static uint32_t seg_flags(uint32_t pf) {
    uint32_t f = VMM_USER;
    if (pf & PF_R) f |= VMM_READ;
    if (pf & PF_W) f |= VMM_WRITE;
    if (pf & PF_X) f |= VMM_EXEC;
    return f;
}

static int load_segment(const uint8_t *image, size_t size, const elf64_phdr_t *ph, uintptr_t bias) {
    uintptr_t vaddr = ph->vaddr + bias;
    if (ph->offset > size || ph->filesz > size - ph->offset) return -1;
    if (ph->filesz > ph->memsz) return -1;
    if (vaddr == 0 || vaddr >= USER_LIMIT) return -1;
    if (ph->memsz > USER_LIMIT - vaddr) return -1;

    uintptr_t start = vaddr & ~(PAGE - 1);
    uintptr_t end = (vaddr + ph->memsz + PAGE - 1) & ~(PAGE - 1);
    uintptr_t file_lo = vaddr;
    uintptr_t file_hi = vaddr + ph->filesz;

    for (uintptr_t va = start; va < end; va += PAGE) {
        uintptr_t pa = vmm_translate(current_space(), va) & ~(PAGE - 1);
        uint32_t flags = seg_flags(ph->flags);
        if (pa) {
            flags |= VMM_READ | VMM_WRITE | VMM_EXEC;
        } else {
            pa = pmm_alloc_page();
            if (!pa) return -1;
            uint8_t *fresh = (uint8_t *)(pa + hhdm_offset);
            for (size_t i = 0; i < PAGE; i++) fresh[i] = 0;
        }
        uint8_t *page = (uint8_t *)(pa + hhdm_offset);

        uintptr_t lo = va > file_lo ? va : file_lo;
        uintptr_t hi = (va + PAGE) < file_hi ? (va + PAGE) : file_hi;
        if (lo < hi) {
            const uint8_t *src = image + ph->offset + (lo - file_lo);
            for (uintptr_t i = 0; i < hi - lo; i++)
                page[(lo - va) + i] = src[i];
        }

        if (vmm_map_user(va, pa, flags) != 0) return -1;
    }
    return 0;
}

int elf_load_info(const void *image, size_t size, struct elf_info *info) {
    if (size < sizeof(elf64_ehdr_t)) return -1;

    const elf64_ehdr_t *eh = image;
    if (*(const uint32_t *)eh->ident != ELF_MAGIC) return -1;
    if (eh->ident[4] != 2 || eh->ident[5] != 1) return -1;
    if ((eh->type != ET_EXEC && eh->type != ET_DYN) || eh->machine != EM_NATIVE) return -1;
    if (eh->phentsize != sizeof(elf64_phdr_t)) return -1;
    if (eh->phoff > size) return -1;
    if ((size_t)eh->phnum * sizeof(elf64_phdr_t) > size - eh->phoff) return -1;
    uintptr_t bias = eh->type == ET_DYN ? DYN_BASE : 0;
    if (eh->entry + bias == 0 || eh->entry + bias >= USER_LIMIT) return -1;

    const elf64_phdr_t *ph = (const elf64_phdr_t *)((const uint8_t *)image + eh->phoff);
    info->phdr = 0;
    info->end = 0;
    for (uint16_t i = 0; i < eh->phnum; i++) {
        if (ph[i].type == PT_PHDR) info->phdr = ph[i].vaddr + bias;
        if (ph[i].type != PT_LOAD) continue;
        if (load_segment(image, size, &ph[i], bias) != 0) return -1;
        if (info->phdr == 0 && ph[i].offset <= eh->phoff && eh->phoff < ph[i].offset + ph[i].filesz)
            info->phdr = ph[i].vaddr + bias + (eh->phoff - ph[i].offset);
        uintptr_t top = (ph[i].vaddr + bias + ph[i].memsz + PAGE - 1) & ~(PAGE - 1);
        if (top > info->end) info->end = top;
    }

    sync_icache();
    info->entry = eh->entry + bias;
    info->phnum = eh->phnum;
    info->phent = eh->phentsize;
    return 0;
}

int elf_load(const void *image, size_t size, uintptr_t *entry) {
    struct elf_info info;
    if (elf_load_info(image, size, &info) != 0) return -1;
    *entry = info.entry;
    return 0;
}
