set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

build_dir := "build"
img := build_dir + "/kosixos.img"

default: run

boot:
    just --justfile boot/justfile --working-directory boot build

img: boot
    dd if=/dev/zero of={{img}} bs=512 count=2880 status=none
    dd if={{build_dir}}/boot/boot1.bin of={{img}} conv=notrunc status=none
    dd if={{build_dir}}/boot/loader.bin of={{img}} seek=1 conv=notrunc status=none

run: img
    qemu-system-x86_64 -drive format=raw,file={{img}} -serial stdio

clean:
    rm -rf {{build_dir}}
