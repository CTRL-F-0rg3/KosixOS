set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

cc := "gcc"
ld := "ld"
zig := "zig"
cflags := "-ffreestanding -fno-stack-protector -fno-pic -mno-red-zone -mcmodel=kernel -mgeneral-regs-only -Ikernel/include -Ithird_party -Wall -Wextra -O2"
zigflags := "-target x86_64-freestanding-none -mcpu=x86_64-sse-sse2-mmx+soft_float -mcmodel=kernel -fno-PIC -mno-red-zone -fno-stack-check -O ReleaseSmall"
ldflags := "-n -T linker.ld -z max-page-size=0x1000"
wip_sources := "kernel/src/sched.c kernel/src/task.c kernel/src/fair.c kernel/src/sched_stub.c"

build_dir := "build"
obj_dir := build_dir + "/obj"
kernel_elf := build_dir + "/kosixos.elf"
user_target := "userspace/target/x86_64-unknown-none/release"
drivers := "displayd ps2d seriald netd intel-gpu amd-gpu"
qemu_devices := "-device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-tablet,bus=xhci.0"
qemu := "qemu-system-x86_64 -M q35 -m 1G -drive format=raw,file=" + build_dir + "/kosixos.img -serial stdio " + qemu_devices
logo_svg := "kosix-logo-flat.svg"
logo_header := "kernel/include/axolotl_vec.h"

default: run

logo:
    cd userspace && cargo run -q --release -p svgvec --target "$(rustc -vV | sed -n 's/^host: //p')" -- ../{{logo_svg}} 340 ../{{logo_header}}

kernel: logo
    mkdir -p {{obj_dir}}
    @objs=""; \
    for src in $(find kernel/src -name '*.c' -o -name '*.S' | sort); do \
        case " {{wip_sources}} " in *" $src "*) continue;; esac; \
        obj="{{obj_dir}}/${src#kernel/src/}.o"; \
        mkdir -p "$(dirname "$obj")"; \
        {{cc}} {{cflags}} -c "$src" -o "$obj"; \
        objs="$objs $obj"; \
    done; \
    for src in $(find kernel/src -name '*.zig' | sort); do \
        obj="{{obj_dir}}/${src#kernel/src/}.o"; \
        mkdir -p "$(dirname "$obj")"; \
        {{zig}} build-obj {{zigflags}} "$src" -femit-bin="$obj"; \
        objs="$objs $obj"; \
    done; \
    {{ld}} {{ldflags}} $objs -o {{kernel_elf}}

user:
    rustup target list --installed | grep -qx x86_64-unknown-none || rustup target add x86_64-unknown-none
    cd userspace && cargo build --release
    mkdir -p {{build_dir}}
    cp {{user_target}}/vgpu {{build_dir}}/vgpu.elf
    cp {{user_target}}/loom {{build_dir}}/loom.elf
    cp {{user_target}}/loomde {{build_dir}}/loomde.elf
    cp {{user_target}}/ttyd {{build_dir}}/ttyd.elf
    cp {{user_target}}/fsd {{build_dir}}/fsd.elf
    cp {{user_target}}/sysd {{build_dir}}/sysd.elf
    for d in {{drivers}}; do cp {{user_target}}/$d {{build_dir}}/$d.elf; done
    mkdir -p {{build_dir}}/root/bin
    cp {{user_target}}/kosh {{build_dir}}/root/bin/kosh
    cp {{user_target}}/kosh {{build_dir}}/root/bin/sh

ports *names:
    bash ports/build.sh {{names}}

std:
    cd userspace/std && RUSTC_BOOTSTRAP=1 cargo build --release
    mkdir -p {{build_dir}}/root/usr/bin
    cp userspace/std/target/x86_64-unknown-kosix/release/hello-std {{build_dir}}/root/usr/bin/

img: kernel user
    just --justfile boot/justfile --working-directory boot img

run: img
    if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then {{qemu}} -enable-kvm -cpu host; else echo "brak dostępu do /dev/kvm, uruchamiam bez KVM"; {{qemu}}; fi

run-tcg: img
    {{qemu}}

clean:
    rm -rf {{build_dir}}
    cd userspace && cargo clean
