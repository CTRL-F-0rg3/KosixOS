#!/bin/sh
# Native side of the Minecraft port, built in the Alpine (musl) tree that
# Servo uses: SDL3 with a KosixOS video driver, a glibc symbol shim for
# the glibc-built LWJGL natives, and a musl build of OpenAL.
# The game itself is not shipped; the minecraft launcher downloads it.
set -e
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
PORT=$ROOT/ports/archiwe/minecraft
SDL_VERSION=3.4.20
SDL_SHA256=f3bb06f55bed9557227a700af2ea62e49497ebdf58037732a731a5fb3ef8581f
SDL_URL=https://github.com/libsdl-org/SDL/releases/download/release-$SDL_VERSION/SDL3-$SDL_VERSION.tar.gz
SRC=$ROOT/build/ports/src
SDL_SRC=$SRC/SDL3-$SDL_VERSION
OUT=$ROOT/build/ports/minecraft
STAGE=$ROOT/build/root
LIBDIR=$STAGE/usr/lib/minecraft
PACKAGES="build-base cmake mesa-dev openal-soft-libs"

in_alpine() {
	"$ROOT/ports/archiwe/servo/alpine.sh" "$@"
}

fetch_sdl() {
	local file=$SRC/SDL3-$SDL_VERSION.tar.gz
	mkdir -p "$SRC"
	[ -f "$file" ] || curl -fsSL -o "$file" "$SDL_URL"
	echo "$SDL_SHA256  $file" | sha256sum -c --quiet
	rm -rf "$SDL_SRC"
	tar -xzf "$file" -C "$SRC"
}

patch_sdl() {
	mkdir -p "$SDL_SRC/src/video/kosix"
	cp "$PORT/sdl/SDL_kosixvideo.c" "$SDL_SRC/src/video/kosix/"
	sed -i 's|^#ifdef SDL_VIDEO_DRIVER_OFFSCREEN$|#ifdef SDL_VIDEO_DRIVER_KOSIX\n    \&KOSIX_bootstrap,\n#endif\n&|' "$SDL_SRC/src/video/SDL_video.c"
	sed -i 's|^extern VideoBootStrap OFFSCREEN_bootstrap;|&\nextern VideoBootStrap KOSIX_bootstrap;|' "$SDL_SRC/src/video/SDL_sysvideo.h"
	sed -i 's|^#cmakedefine SDL_VIDEO_DRIVER_OFFSCREEN 1|&\n#cmakedefine SDL_VIDEO_DRIVER_KOSIX 1|' "$SDL_SRC/include/build_config/SDL_build_config.h.cmake"
	cat >> "$SDL_SRC/CMakeLists.txt.kosix" <<EOF
if(SDL_VIDEO)
  set(SDL_VIDEO_DRIVER_KOSIX 1)
  sdl_glob_sources("\${SDL3_SOURCE_DIR}/src/video/kosix/*.c")
  sdl_include_directories(PRIVATE SYSTEM "/kosix/userspace/archiwe/c/libkosix/include")
  sdl_link_dependency(kosix LIBS "/kosix/build/root/usr/lib/libkosix.so")
endif()
EOF
	sed -i "/^# Platform-independent options/r $SDL_SRC/CMakeLists.txt.kosix" "$SDL_SRC/CMakeLists.txt"
}

build_sdl() {
	local rel=${SDL_SRC#$ROOT/} out=${OUT#$ROOT/}/sdl
	# the tree carries a harmless linux-pam error from bwrap, so check the packages instead
	in_alpine "apk add --no-progress $PACKAGES >/dev/null 2>&1; apk info -e $PACKAGES >/dev/null"
	in_alpine "cmake -S $rel -B $out -DCMAKE_BUILD_TYPE=Release -DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF \
		-DSDL_X11=OFF -DSDL_WAYLAND=OFF -DSDL_KMSDRM=OFF -DSDL_VULKAN=OFF -DSDL_OFFSCREEN=ON -DSDL_DUMMYVIDEO=OFF \
		-DSDL_AUDIO=OFF -DSDL_CAMERA=OFF -DSDL_HIDAPI=OFF -DSDL_DBUS=OFF -DSDL_IBUS=OFF -DSDL_LIBUDEV=OFF -DSDL_PIPEWIRE=OFF -DSDL_PULSEAUDIO=OFF -DSDL_UNIX_CONSOLE_BUILD=ON >/dev/null"
	in_alpine "cmake --build $out -j$(nproc) >/dev/null"
}

build_shim() {
	mkdir -p "$OUT"
	in_alpine "gcc -O2 -Wall -Wextra -fPIC -shared ports/archiwe/minecraft/glibc-shim.c -o ${OUT#$ROOT/}/libglibc-shim.so"
	# glibc builds list the glibc loader as a dependency; an empty library answers to its name
	in_alpine "echo > /tmp/empty.c && gcc -fPIC -shared -Wl,-soname,ld-linux-x86-64.so.2 /tmp/empty.c -o ${OUT#$ROOT/}/ld-linux-x86-64.so.2"
}

stage() {
	rm -rf "$LIBDIR"
	mkdir -p "$LIBDIR"
	cp -L "$OUT/sdl/libSDL3.so.0" "$LIBDIR/libSDL3.so"
	cp "$OUT/libglibc-shim.so" "$OUT/ld-linux-x86-64.so.2" "$PORT/alsoft.conf" "$LIBDIR/"
	local dest=/kosix/${LIBDIR#$ROOT/}
	in_alpine "cp -L /usr/lib/libopenal.so.1 $dest/libopenal.so && \
		ldd /usr/lib/libopenal.so.1 | awk '/=>/ { print \$3 }' | grep -v -e ld-musl -e libc.musl | xargs -r cp -L -t $dest"
}

fetch_sdl
patch_sdl
build_sdl
build_shim
stage
echo "minecraft: biblioteki w ${LIBDIR#$STAGE}"
