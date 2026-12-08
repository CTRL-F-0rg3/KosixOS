#ifndef KOSIX_DEV_ACPI_H
#define KOSIX_DEV_ACPI_H

#include <stdbool.h>

bool acpi_init(void);
void acpi_poweroff(void);
void acpi_reboot(void);

#endif
//OK