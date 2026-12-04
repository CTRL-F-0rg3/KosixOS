set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

cc := "gcc"
ld := "ld"
cflags := "-ffreestanding -fno-stack-protector -fno-pic -mno-red-zone -mcmodel=kernel -mgeneral-regs-only -Ikernel/include -Ithird_party -Wall -Wextra -O2"
ldflags := "-n -T linker.ld -z max-page-size=0x1000"

build_dir := "build"
obj_dir := build_dir + "/obj"
kernel_elf := build_dir + "/kosixos.elf"

default: run

kernel:
    mkdir -p {{obj_dir}}
    @srcs=$(find kernel/src -name '*.c' | sort); \
    objs=""; \
    for src in $srcs; do \
        obj="{{obj_dir}}/${src#kernel/src/}"; \
        obj="${obj%.c}.o"; \
        mkdir -p "$(dirname "$obj")"; \
        {{cc}} {{cflags}} -c "$src" -o "$obj"; \
        objs="$objs $obj"; \
    done; \
    {{ld}} {{ldflags}} $objs -o {{kernel_elf}}

img: kernel
    just --justfile boot/justfile --working-directory boot img

run: img
    qemu-system-x86_64 -M q35 -drive format=raw,file={{build_dir}}/kosixos.img -serial stdio

clean:
    rm -rf {{build_dir}}
