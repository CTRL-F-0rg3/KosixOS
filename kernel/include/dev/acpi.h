#ifndef KOSIX_DEV_ACPI_H
#define KOSIX_DEV_ACPI_H

#include <stdbool.h>
#include <stdint.h>

bool acpi_init(void);
void acpi_poweroff(void);
void acpi_reboot(void);

/* Mapped table with the given signature ("APIC", "HPET", "MCFG"...), or NULL. */
const uint8_t *acpi_table(const char *sig);
const uint8_t *acpi_table_nth(const char *sig, unsigned n);
uint32_t acpi_pm_timer_port(void);
bool acpi_pm_timer_32bit(void);
bool acpi_may_have_8042(void);

#endif
