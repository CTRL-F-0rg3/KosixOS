set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

cc := "gcc"
ld := "ld"
zig := "zig"
cflags := "-ffreestanding -fno-stack-protector -fno-pic -mno-red-zone -mcmodel=kernel -mgeneral-regs-only -fno-omit-frame-pointer -Ikernel/include -Ibuild/generated -Ithird_party -Wall -Wextra -O2"
zigflags := "-target x86_64-freestanding-none -mcpu=x86_64-sse-sse2-mmx+soft_float -mcmodel=kernel -fno-PIC -mno-red-zone -fno-stack-check -O ReleaseSmall"
ldflags := "-n -T linker.ld -z max-page-size=0x1000"
wip_sources := ""

build_dir := "build"
obj_dir := build_dir + "/obj"
kernel_elf := build_dir + "/kosixos.elf"
user_target := "userspace/target/x86_64-unknown-none/release"
drivers := "displayd ps2d seriald netd btd"
hw_drivers := "intel-gen7 intel-gen9 intel-gen12 intel-arc amd-gpu i2chidd soundd"
qemu_devices := "-device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-tablet,bus=xhci.0"
qemu := "qemu-system-x86_64 -M q35 -m 7G -drive format=raw,file=" + build_dir + "/kosixos.img -serial stdio " + qemu_devices
logo_svg := "kosix-logo-flat.svg"
logo_header := "kernel/include/axolotl_vec.h"

default: run

logo:
    if [ -f {{logo_svg}} ]; then cd userspace && cargo run -q --release -p svgvec --bin svgvec --target "$(rustc -vV | sed -n 's/^host: //p')" -- ../{{logo_svg}} 340 ../{{logo_header}}; fi

# Regenerates the kernel console font (only needed when changing the font).
font:
    cd userspace && cargo run -q --release -p svgvec --bin fontgen --target "$(rustc -vV | sed -n 's/^host: //p')" -- assets/fonts/NotoSansMono-Regular.ttf ../kernel/include/font8x16.h

version_file := "VERSION"
build_number_file := build_dir + "/build-number"
generated_dir := build_dir + "/generated"

version:
    mkdir -p {{generated_dir}}
    @version=$(cat {{version_file}}); \
    build=$(cat {{build_number_file}} 2>/dev/null || echo 0); \
    date=$(date +%Y-%m-%d); \
    printf '%s\n' "#ifndef KOSIX_VERSION_H" "#define KOSIX_VERSION_H" \
        "#define KOSIX_VERSION \"$version\"" \
        "#define KOSIX_BUILD $build" \
        "#define KOSIX_BUILD_DATE \"$date\"" \
        "#define KOSIX_VERSION_FULL \"$version-b$build ($date)\"" \
        "#endif" > {{generated_dir}}/version.h.new; \
    cmp -s {{generated_dir}}/version.h.new {{generated_dir}}/version.h || mv {{generated_dir}}/version.h.new {{generated_dir}}/version.h; \
    rm -f {{generated_dir}}/version.h.new

bump-build:
    mkdir -p {{build_dir}}
    echo $(( $(cat {{build_number_file}} 2>/dev/null || echo 0) + 1 )) > {{build_number_file}}

kernel: logo version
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
    {{ld}} {{ldflags}} $objs -o {{kernel_elf}}; \
    nm -n {{kernel_elf}} | awk 'BEGIN { print "#include \"ksyms.h\""; print "const struct ksym g_ksyms[] = {" } \
        $2 ~ /^[tT]$/ { printf "  {0x%sULL, \"%s\"},\n", $1, $3; n++ } \
        END { print "  {0, 0}};"; printf "const unsigned g_ksyms_count = %d;\n", n }' > {{obj_dir}}/ksyms_gen.c; \
    {{cc}} {{cflags}} -c {{obj_dir}}/ksyms_gen.c -o {{obj_dir}}/ksyms_gen.o; \
    {{ld}} {{ldflags}} $objs {{obj_dir}}/ksyms_gen.o -o {{kernel_elf}}.tmp; \
    nm -n {{kernel_elf}} | grep -i " t " > {{obj_dir}}/syms1; nm -n {{kernel_elf}}.tmp | grep -i " t " > {{obj_dir}}/syms2; \
    cmp -s {{obj_dir}}/syms1 {{obj_dir}}/syms2 || { echo "ksyms: adresy funkcji się przesunęły"; exit 1; }; \
    mv {{kernel_elf}}.tmp {{kernel_elf}}

user:
    rustup target list --installed | grep -qx x86_64-unknown-none || rustup target add x86_64-unknown-none
    cd userspace && cargo build --release
    mkdir -p {{build_dir}}
    cp {{user_target}}/vgpu {{build_dir}}/vgpu.elf
    cp {{user_target}}/loom {{build_dir}}/loom.elf
    cp {{user_target}}/greeter {{build_dir}}/greeter.elf
    cp {{user_target}}/authd {{build_dir}}/authd.elf
    cp {{user_target}}/piped {{build_dir}}/piped.elf
    cp {{user_target}}/ttyd {{build_dir}}/ttyd.elf
    cp {{user_target}}/fsd {{build_dir}}/fsd.elf
    cp {{user_target}}/sysd {{build_dir}}/sysd.elf
    for d in {{drivers}}; do cp {{user_target}}/$d {{build_dir}}/$d.elf; done
    mkdir -p {{build_dir}}/root/usr/lib/drivers
    for d in {{hw_drivers}}; do cp {{user_target}}/$d {{build_dir}}/root/usr/lib/drivers/$d; done
    rm -f {{build_dir}}/intel-gpu.elf {{build_dir}}/amd-gpu.elf {{build_dir}}/i2chidd.elf {{build_dir}}/soundd.elf
    mkdir -p {{build_dir}}/root/bin
    cp {{user_target}}/kosh {{build_dir}}/root/bin/kosh
    cp {{user_target}}/kosh {{build_dir}}/root/bin/sh
    for b in login su; do cp {{user_target}}/$b {{build_dir}}/root/bin/$b; done
    mkdir -p {{build_dir}}/root/usr/bin
    cp {{user_target}}/kterm {{build_dir}}/root/usr/bin/kterm
    for b in login-screen sudo passwd useradd userdel usermod groupadd id touchpad power play volume; do cp {{user_target}}/$b {{build_dir}}/root/usr/bin/$b; done
    cp {{user_target}}/sys-demo {{build_dir}}/root/usr/bin/sysdemo
    for d in userspace/de/*/; do [ -f "$d/Cargo.toml" ] || continue; n=$(basename "$d"); cp {{user_target}}/$(echo "$n" | tr - _) {{build_dir}}/root/usr/bin/$n; done
    for d in userspace/apps/*/; do [ -f "$d/Cargo.toml" ] || continue; n=$(sed -n 's/^name = "\(.*\)"/\1/p' "$d/Cargo.toml" | head -1); cp {{user_target}}/$n {{build_dir}}/root/usr/bin/$n; done
    mkdir -p {{build_dir}}/root/usr/share/icons/apps
    cp icons_app/ikony-bez-ramek/*.svg {{build_dir}}/root/usr/share/icons/apps/
    mkdir -p {{build_dir}}/root/usr/share/fonts
    cp userspace/assets/fonts/*.ttf userspace/assets/fonts/OFL.txt {{build_dir}}/root/usr/share/fonts/
    rm -rf {{build_dir}}/root/usr/src/kosix
    for c in rt wire vise vise-macros sound sys/theme sys/widgets sys/app sys/shell sys/wallpaper; do mkdir -p {{build_dir}}/root/usr/src/kosix/$c && cp -r userspace/$c/Cargo.toml userspace/$c/src {{build_dir}}/root/usr/src/kosix/$c/; done
    for c in egui eframe; do mkdir -p {{build_dir}}/root/usr/src/kosix/$c && cp -r userspace/std/$c/src {{build_dir}}/root/usr/src/kosix/$c/ && sed 's|"\.\./\.\./|"../|' userspace/std/$c/Cargo.toml > {{build_dir}}/root/usr/src/kosix/$c/Cargo.toml; done
    mkdir -p {{build_dir}}/root/etc && cp {{version_file}} {{build_dir}}/root/etc/kosix-version
    just ports-check

ports *names:
    bash ports/build.sh {{names}}

# Builds musl and the cross toolchain (needed to link std programs) if they are missing.
ports-toolchain:
    @need=""; \
    for f in build/sysroot/usr/lib/libc.a:musl build/cross/bin/x86_64-kosix-ld:binutils build/cross/bin/x86_64-kosix-gcc:gcc build/toolchain/bin/x86_64-kosix-gcc:toolchain build/toolchain/bin/x86_64-kosix-dynamic-gcc:toolchain; do \
        [ -e "${f%%:*}" ] || case " $need " in *" ${f##*:} "*) ;; *) need="$need ${f##*:}";; esac; \
    done; \
    if [ -n "$need" ]; then echo "budowanie toolchaina:$need"; bash ports/build.sh $need; fi

# Builds the ports every ISO must carry (musl, toolchain, rustc + cargo) if they are missing.
ports-base: ports-toolchain
    @need=""; \
    for f in {{build_dir}}/root/usr/bin/cargo:rust {{build_dir}}/root/.cargo/config.toml:rust {{build_dir}}/root/usr/lib/libgcc_s.so.1:rust; do \
        [ -e "${f%%:*}" ] || case " $need " in *" ${f##*:} "*) ;; *) need="$need ${f##*:}";; esac; \
    done; \
    if [ -n "$need" ]; then echo "budowanie brakujących portów bazowych:$need"; bash ports/build.sh $need; fi

# Lists optional ports missing from build/root (they are not part of the git tree).
ports-check:
    @missing=""; \
    for f in lib/ld-musl-x86_64.so.1:musl usr/bin/nvim:nvim usr/bin/vim:vim usr/bin/tcc:tinycc usr/bin/sysgallery:sys usr/bin/rustc:rust usr/bin/cargo:rust usr/bin/java:java usr/bin/rustpython:rustpython usr/bin/vlc:"ffmpeg vlc-kosix"; do \
        [ -e "{{build_dir}}/root/${f%%:*}" ] || missing="$missing ${f##*:}"; \
    done; \
    if [ -n "$missing" ]; then \
        echo "uwaga: brak portów:$missing"; \
        echo "  obraz powstanie bez nich (ok. 130 MB); pełny system: just ports, potem just iso"; \
    fi

fetch:
    ports/servo/alpine.sh "cd userspace/kosix-fetch && RUSTFLAGS='-C target-feature=-crt-static' CARGO_TARGET_DIR=/kosix/build/ports/fetch-target cargo build --release --target x86_64-unknown-linux-musl"
    install -Dm755 build/ports/fetch-target/x86_64-unknown-linux-musl/release/kosix-fetch {{build_dir}}/root/usr/bin/kosix-fetch

browser:
    ports/servo/build.sh

# SDL3 with the KosixOS video driver, OpenAL and the glibc shim for Minecraft (launcher: just ports java).
minecraft:
    ports/minecraft/build.sh

# Puts the game files (from Mojang, ~600 MB) into the image's ~/.minecraft, so
# the first start needs no download. Only for your own image: do not share it.
minecraft-gra wersja="najnowsza":
    bash ports/build.sh java
    java -Duser.home={{build_dir}}/root/home/kosix -cp {{build_dir}}/root/usr/share/java/minecraft.jar Minecraft pobierz {{wersja}}

# Rust toolchain "kosix" (rustup): std and libc patched for target_os = "kosix" (ports/rust-kosix).
# Rebuilt when the port or the target spec changes; cargo does not track std sources, so the
# std workspace's target directory is cleared then.
rust-kosix:
    @stamp=build/rust-kosix/.built; \
    if ! rustup toolchain list | grep -q '^kosix' || [ ! -f $stamp ] || [ -n "$(find ports/rust-kosix userspace/std/x86_64-unknown-kosix.json -newer $stamp)" ]; then \
        bash ports/build.sh rust-kosix && touch $stamp && rm -rf userspace/std/target/x86_64-unknown-kosix; \
    fi

# Rust programs using std (target x86_64-unknown-kosix): egui apps, hello-std.
std: ports-toolchain rust-kosix
    cd userspace/std && RUSTC_BOOTSTRAP=1 cargo build --release
    mkdir -p {{build_dir}}/root/usr/bin
    for b in hello-std egui-demo cube-app-meneger; do cp userspace/std/target/x86_64-unknown-kosix/release/$b {{build_dir}}/root/usr/bin/; done

xore_repo := "Xore-L"
xore := xore_repo + "/selfhost/build/xore"
xore_out := build_dir + "/xore"

# Programs written in xore (userspace/xore/*/xore.toml) and the xore libraries for /usr/lib/xore.
xore: ports-toolchain
    [ -f {{xore_repo}}/bootstrap.sh ] || git submodule update --init {{xore_repo}}
    [ -x {{xore}} ] || {{xore_repo}}/bootstrap.sh --quick
    mkdir -p {{build_dir}}/root/usr/bin {{build_dir}}/root/usr/lib/xore
    for d in userspace/xore/*/; do \
        [ -f "$d/xore.toml" ] || continue; n=$(basename "$d"); \
        XORE_LIB="$PWD/{{xore_repo}}/lib" XORE_PATH="$PWD/userspace/xore/lib" PATH="$PWD/build/toolchain/bin:$PATH" \
            {{xore}} build "$d" --out-dir {{xore_out}}/$n | grep -v '^ *Compiling'; \
        if [ -f {{xore_out}}/$n/$n.elf ]; then cp {{xore_out}}/$n/$n.elf {{build_dir}}/root/usr/bin/$n; else cp {{xore_out}}/$n/$n {{build_dir}}/root/usr/bin/$n; fi; \
    done
    rm -rf {{build_dir}}/root/usr/lib/xore/core {{build_dir}}/root/usr/lib/xore/std {{build_dir}}/root/usr/lib/xore/kosix
    cp -r {{xore_repo}}/lib/core {{xore_repo}}/lib/std userspace/xore/lib/kosix {{build_dir}}/root/usr/lib/xore/

img: kernel user std xore
    just --justfile boot/justfile --working-directory boot img

# kboot: KosixOS's own Limine-protocol bootloader in xore and FASM (boot/kboot):
# UEFI on x86_64, AArch64 and RISC-V, and legacy BIOS on x86_64.
kboot:
    [ -f {{xore_repo}}/bootstrap.sh ] || git submodule update --init {{xore_repo}}
    [ -x {{xore}} ] || {{xore_repo}}/bootstrap.sh --quick
    boot/kboot/build.sh tools
    for target in "uefi x86_64" "bios x86_64" "uefi aarch64" "uefi riscv64"; do boot/kboot/build.sh $target | grep -v '^ *Compiling'; done

# kboot with a small Limine-protocol test kernel on every target, each booted in QEMU.
kboot-test:
    boot/kboot/test/all.sh

# The disk image with kboot instead of Limine (UEFI and BIOS).
img-kboot: kernel user std xore kboot
    just --justfile boot/justfile --working-directory boot loader=kboot img

# Boot the kboot image: firmware="uefi" (OVMF) or "bios" (SeaBIOS).
run-kboot firmware="uefi": img-kboot
    @accel=""; if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then accel="-enable-kvm -cpu host"; fi; \
    uefi=""; if [ "{{firmware}}" = uefi ]; then \
        cp /usr/share/edk2/x64/OVMF_VARS.4m.fd {{build_dir}}/kboot-vars.fd; \
        uefi="-drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd -drive if=pflash,format=raw,file={{build_dir}}/kboot-vars.fd"; \
    fi; \
    {{qemu}} -smp 4 $accel $uefi

# Live ISO (USB/DVD, UEFI + BIOS): system in RAM, disks read-only.
iso: bump-build kernel user std xore ports-base
    just --justfile boot/justfile --working-directory boot version="$(cat {{version_file}})" build="$(cat {{build_number_file}})" iso

# Boot the live ISO in QEMU with UEFI firmware (OVMF), an NVMe disk and USB.
run-iso: iso
    @ovmf=""; for f in /usr/share/edk2/x64/OVMF_CODE.4m.fd /usr/share/edk2-ovmf/x64/OVMF_CODE.fd /usr/share/OVMF/OVMF_CODE.fd /usr/share/ovmf/x64/OVMF.fd; do [ -f "$f" ] && ovmf="$f" && break; done; \
    [ -f {{build_dir}}/nvme.img ] || dd if=/dev/zero of={{build_dir}}/nvme.img bs=1M count=64 status=none; \
    accel=""; if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then accel="-enable-kvm -cpu host"; fi; \
    qemu-system-x86_64 -M q35 -m 2G $accel ${ovmf:+-drive if=pflash,format=raw,readonly=on,file=$ovmf} \
        -cdrom {{build_dir}}/kosixos-live.iso -boot d -serial stdio \
        -drive file={{build_dir}}/nvme.img,if=none,id=nvm,format=raw -device nvme,serial=kosix0,drive=nvm \
        {{qemu_devices}} -device usb-hub,bus=xhci.0,port=1 -device usb-kbd,bus=xhci.0,port=1.1 -nic user,model=e1000e

run: img
    if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then {{qemu}} -enable-kvm -cpu host; else echo "brak dostępu do /dev/kvm, uruchamiam bez KVM"; {{qemu}}; fi

run-tcg: img
    {{qemu}}

studio project="desktops/aurora":
    cd tools/studio && /usr/bin/python3 -m kstudio "{{justfile_directory()}}/{{project}}"

studio-generate project="desktops/aurora":
    cd tools/studio && /usr/bin/python3 -m kstudio --generate "{{justfile_directory()}}/{{project}}"

docs_header := justfile_directory() + "/" + build_dir + "/docs/rustdoc-header.html"

# Documentation: API of both Rust workspaces (cargo doc) and the manuals as HTML and PDF, in build/docs.
docs: docs-api docs-manual

docs-api:
    /usr/bin/python3 tools/docs/build.py header
    rm -rf userspace/target/x86_64-unknown-none/doc userspace/std/target/x86_64-unknown-kosix/doc
    cd userspace && RUSTDOCFLAGS="--html-in-header {{docs_header}}" cargo doc --workspace --no-deps --lib --exclude svgvec
    rustup component list --installed | grep -q '^rust-src' || rustup component add rust-src
    cd userspace/std && RUSTC_BOOTSTRAP=1 RUSTDOCFLAGS="--html-in-header {{docs_header}}" cargo doc -p egui -p eframe

# Manuals only (docs/manual/*.md -> build/docs and docs/manual/pdf), without rebuilding the API.
docs-manual:
    /usr/bin/python3 tools/docs/build.py all

clean:
    rm -rf {{build_dir}}
    cd userspace && cargo clean
