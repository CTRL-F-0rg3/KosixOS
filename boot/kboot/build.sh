#!/bin/sh
# Builds kboot for one firmware/CPU pair:
#   ./build.sh uefi x86_64    ->  build/uefi-x86_64/BOOTX64.EFI
#   ./build.sh uefi aarch64   ->  build/uefi-aarch64/BOOTAA64.EFI
#   ./build.sh uefi riscv64   ->  build/uefi-riscv64/BOOTRISCV64.EFI
#   ./build.sh bios x86_64    ->  build/bios-x86_64/kboot-mbr.bin, kboot-bios.sys
#   ./build.sh tools          ->  build/elf2efi, build/kboot-install (host programs)
set -e
cd "$(dirname "$0")"
platform=${1:-uefi}
cpu=${2:-x86_64}
xore_dir=$(cd "${XORE_DIR:-../../Xore-L}" && pwd)
xore=${XORE:-$xore_dir/selfhost/build/xore}
export XORE_LIB=$xore_dir/lib

if [ "$platform" = tools ]; then
    mkdir -p build
    (cd tools && "$xore" build elf2efi.xore -o ../build/elf2efi && "$xore" build kboot-install.xore -o ../build/kboot-install)
    exit 0
fi

case $cpu in
    x86_64) triple=x86_64-unknown-none-elf; efi=BOOTX64.EFI ;;
    aarch64) triple=aarch64-unknown-none-elf; efi=BOOTAA64.EFI ;;
    riscv64) triple=riscv64-unknown-none-elf; efi=BOOTRISCV64.EFI ;;
    *) echo "unknown CPU: $cpu" >&2; exit 1 ;;
esac
out=build/$platform-$cpu
mkdir -p "$out"

case $platform in
    uefi)
        [ -x build/elf2efi ] || "$0" tools
        XORE_LD=$PWD/link/ld-pie.sh XORE_PATH=lib:platform/uefi:cpu/$cpu \
            "$xore" build main.xore --target "$triple" --emit elf --linker-script link/uefi.ld -o "$out/kboot.elf"
        build/elf2efi "$out/kboot.elf" "$out/$efi"
        ;;
    bios)
        [ "$cpu" = x86_64 ] || { echo "BIOS exists only on x86_64" >&2; exit 1; }
        XORE_PATH=lib:platform/bios:cpu/x86_64 \
            "$xore" build main.xore --target "$triple" --emit elf --linker-script link/bios.ld -o "$out/kboot-core.elf"
        llvm-objcopy -O binary "$out/kboot-core.elf" "$out/kboot-core.bin"
        fasm bios/mbr.asm "$out/kboot-mbr.bin" >/dev/null
        fasm bios/stage2.asm "$out/stage2.bin" >/dev/null
        # stage 2 padded to 32 KiB, then the core: the MBR loads both to 0x8000, the core lands at 0x10000
        cp "$out/stage2.bin" "$out/kboot-bios.sys"
        truncate -s 32768 "$out/kboot-bios.sys"
        cat "$out/kboot-core.bin" >> "$out/kboot-bios.sys"
        size=$(stat -c %s "$out/kboot-bios.sys")
        [ "$size" -le $((0x68000)) ] || { echo "kboot-bios.sys is too large ($size B)" >&2; exit 1; }
        ;;
    *) echo "unknown platform: $platform" >&2; exit 1 ;;
esac
