#!/bin/sh
# Test disk for one CPU: GPT, ESP (FAT32) with kboot, the test kernel, a module and limine.conf.
#   ./make-disk.sh aarch64   ->  ../build/test-aarch64/disk.img
set -e
cd "$(dirname "$0")"
cpu=${1:-x86_64}
case $cpu in
    x86_64) efi=BOOTX64.EFI ;;
    aarch64) efi=BOOTAA64.EFI ;;
    riscv64) efi=BOOTRISCV64.EFI ;;
esac
out=../build/test-$cpu
disk=$out/disk.img
cp ../build/uefi-$cpu/$efi "$out/$efi"
printf 'kboot module test\n' > "$out/hello.txt"
cat > "$out/limine.conf" <<CONF
timeout: 1
interface_branding: kboot test ($cpu)

/Jądro testowe kboot
    comment: sprawdza odpowiedzi protokołu Limine
    protocol: limine
    path: boot():/boot/kernel.elf
    cmdline: test=1 cpu=$cpu
    module_path: boot():/boot/hello.txt
    module_string: moduł testowy

/Druga pozycja (ten sam test)
    protocol: limine
    path: boot():/boot/kernel.elf
CONF
rm -f "$disk"
dd if=/dev/zero of="$disk" bs=1M count=64 status=none
# x86_64: a "BIOS boot" partition for the BIOS stage, like the KosixOS image
if [ "$cpu" = x86_64 ]; then
    parted -s "$disk" mklabel gpt mkpart BIOS 1MiB 2MiB set 1 bios_grub on mkpart ESP fat32 2MiB 63MiB set 2 esp on
    esp="$disk@@2M"
else
    parted -s "$disk" mklabel gpt mkpart ESP fat32 1MiB 63MiB set 1 esp on
    esp="$disk@@1M"
fi
mformat -F -i "$esp" ::
mmd -i "$esp" ::/EFI ::/EFI/BOOT ::/boot
mcopy -i "$esp" "$out/$efi" "::/EFI/BOOT/$efi"
mcopy -i "$esp" "$out/kernel.elf" ::/boot/kernel.elf
mcopy -i "$esp" "$out/hello.txt" ::/boot/hello.txt
mcopy -i "$esp" "$out/limine.conf" ::/boot/limine.conf
if [ "$cpu" = x86_64 ] && [ -f ../build/bios-x86_64/kboot-bios.sys ]; then
    ../build/kboot-install "$disk" ../build/bios-x86_64/kboot-mbr.bin ../build/bios-x86_64/kboot-bios.sys
fi
