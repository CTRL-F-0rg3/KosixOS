#include <stddef.h>
#include <stdint.h>
#include "limine.h"

__attribute__((used, section(".limine_requests")))
static volatile struct limine_memmap_request memmap_request = {
    .id = LIMINE_MEMMAP_REQUEST_ID,
    .revision = 0
};

typedef struct {
    uint64_t usable_bytes;
    uint64_t reclaimable_bytes;
    uint64_t highest_phys_end;
} mem_stats_t;

static mem_stats_t scan_memmap(void) {
    mem_stats_t stats = {0};
    if (memmap_request.response == NULL) {
        return stats;
    }

    struct limine_memmap_response *resp = memmap_request.response;
    for (uint64_t i = 0; i < resp->entry_count; i++) {
        struct limine_memmap_entry *e = resp->entries[i];
        uint64_t end = e->base + e->length;
        if (end > stats.highest_phys_end) {
            stats.highest_phys_end = end;
        }

        if (e->type == LIMINE_MEMMAP_USABLE) {
            stats.usable_bytes += e->length;
        } else if (e->type == LIMINE_MEMMAP_BOOTLOADER_RECLAIMABLE) {
            stats.reclaimable_bytes += e->length;
        }
    }
    return stats;
}
