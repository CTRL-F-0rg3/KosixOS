#!/usr/bin/env bash
# Buduje jądro xore i obraz płyty z bootloaderem Limine.
#
# Użycie: kernel/build.sh           — build/kernel.elf i build/xore-kernel.iso
#         kernel/build.sh run       — to samo i uruchomienie w QEMU (BIOS; port szeregowy na terminalu)
#         kernel/build.sh run-uefi  — uruchomienie w QEMU z UEFI (OVMF z $OVMF albo edk2)
#
# Potrzebne: cargo (kompilator xore), clang, ld.lld, xorriso, limine, qemu-system-x86_64.
# Pliki Limine bierzemy z /usr/share/limine (albo z $LIMINE_DIR).
set -euo pipefail
kernel="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$kernel")"
limine_dir="${LIMINE_DIR:-/usr/share/limine}"
build="$kernel/build"
mkdir -p "$build"

# 1. Klej w C (żądania Limine, wejście, port szeregowy) → bitcode lib/limine/lib.xrb.
#    Bez biblioteki C i bez czerwonej strefy (jądro nie może na niej polegać).
clang -c -emit-llvm -O2 -ffreestanding -fno-stack-protector -fno-stack-check -fPIC \
    -mno-red-zone -fno-builtin -nostdlib \
    "$kernel/lib/limine/limine.c" -o "$kernel/lib/limine/lib.xrb"

# 2. Jądro: xore → .elf bez systemu, połączony według linker.ld.
(cd "$root" && cargo build --release --quiet)
"$root/target/release/xore" build "$kernel/main.xore" --emit elf \
    --linker-script "$kernel/linker.ld" -o "$build/kernel.elf"

# 3. Obraz płyty: jądro, konfiguracja i pliki Limine (BIOS i UEFI).
iso_root="$build/iso_root"
rm -rf "$iso_root"
mkdir -p "$iso_root/boot/limine" "$iso_root/EFI/BOOT"
cp "$build/kernel.elf" "$iso_root/boot/kernel.elf"
cp "$kernel/limine.conf" "$iso_root/boot/limine/"
cp "$limine_dir/limine-bios.sys" "$limine_dir/limine-bios-cd.bin" \
    "$limine_dir/limine-uefi-cd.bin" "$iso_root/boot/limine/"
cp "$limine_dir/BOOTX64.EFI" "$iso_root/EFI/BOOT/"
xorriso -as mkisofs -R -r -J -b boot/limine/limine-bios-cd.bin \
    -no-emul-boot -boot-load-size 4 -boot-info-table -hfsplus \
    -apm-block-size 2048 --efi-boot boot/limine/limine-uefi-cd.bin \
    -efi-boot-part --efi-boot-image --protective-msdos-label \
    "$iso_root" -o "$build/xore-kernel.iso" 2> /dev/null
limine bios-install "$build/xore-kernel.iso" > /dev/null 2>&1
echo "     Created $build/xore-kernel.iso"

# 4. Uruchomienie.
case "${1:-}" in
    run)
        qemu-system-x86_64 -cdrom "$build/xore-kernel.iso" -m 256M -serial stdio
        ;;
    run-uefi)
        ovmf="${OVMF:-/usr/share/edk2/x64/OVMF.4m.fd}"
        qemu-system-x86_64 -bios "$ovmf" -cdrom "$build/xore-kernel.iso" -m 256M -serial stdio
        ;;
esac
