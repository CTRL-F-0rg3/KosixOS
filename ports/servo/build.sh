#!/bin/sh
set -e
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
ALPINE_VERSION=3.25.0
ALPINE_SHA256=2ca566adec81d9e0002c2a50366c3a139236bfc9b5763165fd02809613bab568
SERVO_COMMIT=$(cat "$ROOT/ports/servo/commit")
SRC=$ROOT/build/ports/src/servo
STAGE=$ROOT/build/root
RUST_VERSION=1.99.1
PACKAGES="build-base clang clang-dev llvm llvm-dev lld cmake curl git gperf freetype-dev harfbuzz-dev fontconfig-dev
mesa-dev mesa-egl mesa-gles mesa-dri-gallium glib-dev xz-dev libunwind-dev m4 python3 perl nasm linux-headers zlib-dev bash rustup
font-noto font-noto-hebrew font-noto-arabic font-noto-thai font-noto-devanagari font-noto-georgian font-noto-armenian font-noto-cjk font-noto-emoji"
in_alpine() {
	"$ROOT/ports/servo/alpine.sh" "$@"
}

prepare_alpine() {
	[ -x "$ROOT/build/alpine/bin/busybox" ] && return
	mkdir -p "$ROOT/build/alpine"
	curl -sSLo "$ROOT/build/alpine.tar.gz" "https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/alpine-minirootfs-$ALPINE_VERSION-x86_64.tar.gz"
	echo "$ALPINE_SHA256  $ROOT/build/alpine.tar.gz" | sha256sum -c
	tar -xzf "$ROOT/build/alpine.tar.gz" -C "$ROOT/build/alpine"
	in_alpine "apk update && apk add --no-progress $(echo $PACKAGES) || true"
	in_alpine "rustup-init -y --default-toolchain $RUST_VERSION --profile minimal"
}

prepare_source() {
	if [ ! -d "$SRC/.git" ]; then
		mkdir -p "$(dirname "$SRC")"
		git clone --filter=blob:none https://github.com/servo/servo.git "$SRC"
	fi
	git -C "$SRC" checkout -q "$SERVO_COMMIT"
	rm -rf "$SRC/ports/plasma-fox"
	cp -r "$ROOT/userspace/plasma-fox" "$SRC/ports/plasma-fox"
	grep -q '"ports/plasma-fox"' "$SRC/Cargo.toml" || sed -i 's|    "ports/servoshell",|    "ports/servoshell",\n    "ports/plasma-fox",|' "$SRC/Cargo.toml"
}

build() {
	in_alpine "cd build/ports/src/servo && RUSTFLAGS='-C target-feature=-crt-static' CARGO_TARGET_DIR=/kosix/build/ports/servo-target cargo build --release -p plasma-fox -j$(nproc)"
}

stage() {
	local bin=$ROOT/build/ports/servo-target/release/plasma-fox
	install -Dm755 "$bin" "$STAGE/usr/bin/plasma-fox"
	install -Dm644 "$ROOT/userspace/plasma-fox/resources/start.html" "$STAGE/usr/share/plasma-fox/start.html"
	in_alpine "sh /kosix/ports/servo/runtime.sh /kosix/build/ports/servo-target/release/plasma-fox /kosix/build/root"
}

prepare_alpine
prepare_source
build
stage
