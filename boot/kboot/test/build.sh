#!/bin/sh
# Builds the kboot test kernel for one CPU: ./build.sh aarch64
set -e
cd "$(dirname "$0")"
cpu=${1:-x86_64}
xore_dir=$(cd "${XORE_DIR:-../../../Xore-L}" && pwd)
xore=${XORE:-$xore_dir/selfhost/build/xore}
case $cpu in
    x86_64) triple=x86_64-unknown-none-elf; cflags="-mgeneral-regs-only -mcmodel=kernel" ;;
    aarch64) triple=aarch64-unknown-none-elf; cflags="-mgeneral-regs-only" ;;
    riscv64) triple=riscv64-unknown-none-elf; cflags="-march=rv64imac -mabi=lp64 -mcmodel=medany" ;;
esac
out=../build/test-$cpu
mkdir -p "$out"
clang --target="$triple" -ffreestanding -fno-pic -fno-stack-protector -O2 $cflags -c requests.c -o "$out/requests.o"
KBOOT_TEST_OBJECT=$PWD/$out/requests.o XORE_LD=$PWD/ld-kernel.sh XORE_LIB=$xore_dir/lib \
    "$xore" build kernel.xore --target "$triple" --emit elf --linker-script kernel.ld -o "$out/kernel.elf"
