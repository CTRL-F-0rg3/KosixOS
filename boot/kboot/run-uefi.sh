#!/bin/sh
# Converts the x86_64 build to BOOTX64.EFI and puts it on the ESP of a test image: ./run-uefi.sh image.img
set -e
cd "$(dirname "$0")"
build/elf2efi build/uefi-x86_64/kboot.elf build/uefi-x86_64/BOOTX64.EFI
mcopy -o -i "$1@@2M" build/uefi-x86_64/BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI
