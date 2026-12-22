#!/bin/bash
# Builds kboot and the test kernel for every target and boots each in QEMU:
# UEFI x86_64, BIOS x86_64, UEFI AArch64, UEFI RISC-V. Passes when every kernel prints "kboot-test: OK".
set -e
cd "$(dirname "$0")"
seconds=${1:-40}
../build.sh tools
for cpu in x86_64 aarch64 riscv64; do
    ../build.sh uefi $cpu
    ./build.sh $cpu
done
../build.sh bios x86_64
for cpu in x86_64 aarch64 riscv64; do
    ./make-disk.sh $cpu >/dev/null
done
failed=0
for target in x86_64 bios aarch64 riscv64; do
    if ./run.sh $target "$seconds" | grep -q 'kboot-test: OK'; then
        echo "$target: OK"
    else
        echo "$target: FAILED (see ../build/test-${target/bios/x86_64}/serial-$target.txt)"
        failed=1
    fi
done
exit $failed
