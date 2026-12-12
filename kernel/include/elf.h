#ifndef ELF_H
#define ELF_H

#include <stdint.h>
#include <stddef.h>

#define ELF_MAGIC 0x464C457Fu
#define ET_EXEC 2
#define ET_DYN 3
#define PT_LOAD 1
#define PT_PHDR 6
#define PF_X 1u
#define PF_W 2u
#define PF_R 4u

#if defined(__x86_64__)
#define EM_NATIVE 62
#elif defined(__aarch64__)
#define EM_NATIVE 183
#elif defined(__riscv)
#define EM_NATIVE 243
#endif

typedef struct {
    uint8_t  ident[16];
    uint16_t type;
    uint16_t machine;
    uint32_t version;
    uint64_t entry;
    uint64_t phoff;
    uint64_t shoff;
    uint32_t flags;
    uint16_t ehsize;
    uint16_t phentsize;
    uint16_t phnum;
    uint16_t shentsize;
    uint16_t shnum;
    uint16_t shstrndx;
} elf64_ehdr_t;

typedef struct {
    uint32_t type;
    uint32_t flags;
    uint64_t offset;
    uint64_t vaddr;
    uint64_t paddr;
    uint64_t filesz;
    uint64_t memsz;
    uint64_t align;
} elf64_phdr_t;

struct elf_info {
    uintptr_t entry;
    uintptr_t phdr;
    uint16_t phnum;
    uint16_t phent;
    uintptr_t end;
};

int elf_load(const void *image, size_t size, uintptr_t *entry);
int elf_load_info(const void *image, size_t size, struct elf_info *info);

#endif
