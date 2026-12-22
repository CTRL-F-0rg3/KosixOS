/* Limine requests for the kboot test kernel, plus the two things xore cannot express here:
   data in a named section and a per-architecture serial port. */
#include <stdint.h>

#define REQUEST __attribute__((used, section(".limine_requests"), aligned(8))) static volatile uint64_t
#define ID(a, b) 0xc7b1dd30df4c8b88, 0x0a82e883a194f07b, a, b

REQUEST base_revision[3] = {0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 3};
REQUEST bootloader_info[6] = {ID(0xf55038d8e2a1202f, 0x279426fcf5f59740), 0, 0};
REQUEST firmware_type[6] = {ID(0x8c2f75d90bef28a8, 0x7045a4688eac00c3), 0, 0};
REQUEST hhdm[6] = {ID(0x48dcf1cb8ad2b852, 0x63984e959a98244b), 0, 0};
REQUEST framebuffer[6] = {ID(0x9d5827dcd881dd75, 0xa3148604f6fab11b), 0, 0};
REQUEST memmap[6] = {ID(0x67cf3d9d378a806f, 0xe304acdfc50c3c62), 0, 0};
REQUEST module[6] = {ID(0x3e7e279702be32af, 0xca1c4f3bd1280cee), 0, 0};
REQUEST cmdline[6] = {ID(0x4b161536e598651e, 0xb390ad4a2f1f303a), 0, 0};
REQUEST dtb[6] = {ID(0xb40ddb48fb54bac7, 0x545081493f81ffb7), 0, 0};
REQUEST rsdp[6] = {ID(0xc5e77b6b397e7b43, 0x27637845accdcf3c), 0, 0};
REQUEST hartid[6] = {ID(0x1369359f025525f9, 0x2ff2a56178391bb6), 0, 0};

/* Response pointer of request `index` (order as above, 0 = base revision "supported" flag). */
uint64_t test_response(uint64_t index) {
    static volatile uint64_t *const table[] = {
        base_revision, bootloader_info, firmware_type, hhdm, framebuffer, memmap, module, cmdline, dtb, rsdp, hartid,
    };
    if (index == 0)
        return base_revision[2] == 0;
    return table[index][5];
}

void test_putc(uint64_t hhdm_base, uint8_t c) {
#if defined(__x86_64__)
    (void)hhdm_base;
    __asm__ volatile("outb %0, %1" ::"a"(c), "Nd"((uint16_t)0x3f8));
#elif defined(__aarch64__)
    volatile uint32_t *uart = (volatile uint32_t *)(hhdm_base + 0x09000000);
    while (uart[6] & 0x20)
        ;
    uart[0] = c;
#elif defined(__riscv)
    (void)hhdm_base;
    register uint64_t a0 __asm__("a0") = c;
    register uint64_t a6 __asm__("a6") = 0;
    register uint64_t a7 __asm__("a7") = 1;
    __asm__ volatile("ecall" : "+r"(a0) : "r"(a6), "r"(a7) : "a1", "memory");
#endif
}
