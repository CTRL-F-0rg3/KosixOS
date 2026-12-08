#ifndef KOSIX_DEV_BLK_H
#define KOSIX_DEV_BLK_H

#include <stdint.h>

uint32_t ahci_init(void);
uint32_t ahci_disk_count(void);
int32_t ahci_disk_info(uint32_t idx, uint64_t *sectors, char *model);
int32_t ahci_read(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys);
int32_t ahci_write(uint32_t idx, uint64_t lba, uint32_t count, uint64_t phys);
int32_t ahci_flush(uint32_t idx);

#endif
//OK