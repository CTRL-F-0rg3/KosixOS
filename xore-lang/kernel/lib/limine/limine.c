// Klej między bootloaderem Limine a jądrem w xore.
//
// Tylko to, czego xore jeszcze nie umie wyrazić:
// - żądania protokołu Limine: zmienne globalne z magicznymi numerami, które bootloader
//   znajduje w pliku jądra i do których wpisuje odpowiedzi (xore nie ma zmiennych globalnych),
// - punkt wejścia: włączenie SSE (Limine go nie włącza, a kod xore może używać rejestrów xmm),
//   potem `_start` wygenerowany przez xore, który woła `main`,
// - instrukcje procesora: zapis do pamięci obrazu, port szeregowy COM1, `hlt`.
// Cała reszta jądra (tekst, czcionka, rysowanie) jest w xore.
//
// Budowanie: clang -c -emit-llvm (patrz kernel/build.sh) → lib.xrb obok lib.xrh.

#include <stdint.h>

#define LIMINE_COMMON_MAGIC 0xc7b1dd30df4c8b88, 0x0a82e883a194f07b

// ---------- żądania ----------

// Wersja protokołu, której oczekujemy; Limine wpisuje 0 do ostatniego pola, gdy ją obsługuje.
__attribute__((used, section(".limine_requests")))
static volatile uint64_t base_revision[3] = { 0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 3 };

struct limine_framebuffer {
    void *address;
    uint64_t width;
    uint64_t height;
    uint64_t pitch;
    uint16_t bpp;
    uint8_t memory_model;
    uint8_t red_mask_size;
    uint8_t red_mask_shift;
    uint8_t green_mask_size;
    uint8_t green_mask_shift;
    uint8_t blue_mask_size;
    uint8_t blue_mask_shift;
};

struct limine_framebuffer_response {
    uint64_t revision;
    uint64_t framebuffer_count;
    struct limine_framebuffer **framebuffers;
};

struct limine_framebuffer_request {
    uint64_t id[4];
    uint64_t revision;
    struct limine_framebuffer_response *response;
};

__attribute__((used, section(".limine_requests")))
static volatile struct limine_framebuffer_request framebuffer_request = {
    .id = { LIMINE_COMMON_MAGIC, 0x9d5827dcd881dd75, 0xa3148604f6fab11b },
    .revision = 0,
};

struct limine_entry_point_request {
    uint64_t id[4];
    uint64_t revision;
    void *response;
    void (*entry)(void);
};

static void limine_entry(void);

__attribute__((used, section(".limine_requests")))
static volatile struct limine_entry_point_request entry_point_request = {
    .id = { LIMINE_COMMON_MAGIC, 0x13d86c035a1cd3e1, 0x2b0caa89d8f3026a },
    .revision = 0,
    .entry = limine_entry,
};

// ---------- punkt wejścia ----------

// `_start` generuje xore (wyrównuje stos i woła `main`).
extern void _start(void);

static void limine_entry(void) {
    // SSE: CR0.EM = 0, CR0.MP = 1, CR4.OSFXSR = 1, CR4.OSXMMEXCPT = 1.
    uint64_t cr0, cr4;
    __asm__ volatile("mov %%cr0, %0" : "=r"(cr0));
    cr0 = (cr0 & ~(1ull << 2)) | (1ull << 1);
    __asm__ volatile("mov %0, %%cr0" ::"r"(cr0));
    __asm__ volatile("mov %%cr4, %0" : "=r"(cr4));
    cr4 |= (1ull << 9) | (1ull << 10);
    __asm__ volatile("mov %0, %%cr4" ::"r"(cr4));
    _start();
}

// ---------- dla xore ----------

int32_t limine_supported(void) {
    return base_revision[2] == 0;
}

static struct limine_framebuffer *first_framebuffer(void) {
    struct limine_framebuffer_response *response = framebuffer_request.response;
    if (response == 0 || response->framebuffer_count == 0) {
        return 0;
    }
    return response->framebuffers[0];
}

uint64_t framebuffer_address(void) {
    struct limine_framebuffer *framebuffer = first_framebuffer();
    return framebuffer ? (uint64_t)framebuffer->address : 0;
}

uint64_t framebuffer_width(void) {
    struct limine_framebuffer *framebuffer = first_framebuffer();
    return framebuffer ? framebuffer->width : 0;
}

uint64_t framebuffer_height(void) {
    struct limine_framebuffer *framebuffer = first_framebuffer();
    return framebuffer ? framebuffer->height : 0;
}

uint64_t framebuffer_pitch(void) {
    struct limine_framebuffer *framebuffer = first_framebuffer();
    return framebuffer ? framebuffer->pitch : 0;
}

uint16_t framebuffer_bpp(void) {
    struct limine_framebuffer *framebuffer = first_framebuffer();
    return framebuffer ? framebuffer->bpp : 0;
}

void write_u32(uint64_t address, uint32_t value) {
    *(volatile uint32_t *)address = value;
}

static void outb(uint16_t port, uint8_t value) {
    __asm__ volatile("outb %0, %1" ::"a"(value), "Nd"(port));
}

static uint8_t inb(uint16_t port) {
    uint8_t value;
    __asm__ volatile("inb %1, %0" : "=a"(value) : "Nd"(port));
    return value;
}

#define COM1 0x3f8

void serial_init(void) {
    outb(COM1 + 1, 0x00); // bez przerwań
    outb(COM1 + 3, 0x80); // dzielnik prędkości...
    outb(COM1 + 0, 0x01); // ...115200 bodów
    outb(COM1 + 1, 0x00);
    outb(COM1 + 3, 0x03); // 8 bitów, bez parzystości, 1 bit stopu
    outb(COM1 + 2, 0xc7); // kolejka FIFO
}

void serial_write(uint8_t byte) {
    while ((inb(COM1 + 5) & 0x20) == 0) {
    }
    outb(COM1, byte);
}

void halt_forever(void) {
    for (;;) {
        __asm__ volatile("cli; hlt");
    }
}
