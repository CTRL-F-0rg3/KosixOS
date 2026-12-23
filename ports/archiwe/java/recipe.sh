VERSION=27.0.1.1
URL=https://github.com/openjdk/jdk27u/archive/refs/tags/jdk-$VERSION-ga.tar.gz
SHA256=024dd1810fd02991a02e9ca1f5f74f69b3e9c5f1d35e926bddea033704397bb0
FONTCONFIG_URL=https://www.freedesktop.org/software/fontconfig/release/fontconfig-2.15.0.tar.xz
FONTCONFIG_SHA256=63a0658d0e06e0fa886106452b58ef04f21f58202ea02a94c39de0d3335d7c0e
CUPS_URL=https://github.com/OpenPrinting/cups/releases/download/v2.4.11/cups-2.4.11-source.tar.gz
CUPS_SHA256=9a88fe1da3a29a917c3fc67ce6eb3178399d68e1a548c6d86c70d9b13651fd71
ZIP_URL=https://downloads.sourceforge.net/infozip/zip30.tar.gz
ZIP_SHA256=f0e8bb1f9b7eb0b01285495a2699df3a4b766784c1765a8f1aeedf63c0806369
BOOT_JDK=${BOOT_JDK:-/usr/lib/jvm/java-27-openjdk}
STAGE=$ROOT/build/root
HOME_DIR=/usr/lib/jvm/java-27
HOST_TOOLS=$ROOT/build/host-tools/bin
TOOLS="java javac jar jshell javap"
APPS="snake kalkulator minecraft"
APP_SOURCES=$ROOT/userspace/archiwe/java

check_boot_jdk() {
	if ! "$BOOT_JDK/bin/java" -version 2>&1 | grep -q "version \"27"; then
		log "potrzebny JDK 27 na hoście (BOOT_JDK=$BOOT_JDK), np. pacman -S jdk-openjdk"
		exit 1
	fi
}

host_zip() {
	[ -x "$HOST_TOOLS/zip" ] && return
	local src
	src=$(unpack "$(fetch "$ZIP_URL" "$ZIP_SHA256")" zip30)
	make -C "$src" -f unix/Makefile generic \
		CC="gcc -std=gnu89 -Wno-implicit-int -Wno-implicit-function-declaration -Wno-incompatible-pointer-types -Wno-builtin-declaration-mismatch" >/dev/null
	install -Dm755 "$src/zip" "$HOST_TOOLS/zip"
}

jdk_headers() {
	local dir=$WORK/jdk-deps/include
	rm -rf "$WORK/jdk-deps"
	mkdir -p "$dir/cups"
	tar -C "$WORK/jdk-deps" -xf "$(fetch "$FONTCONFIG_URL" "$FONTCONFIG_SHA256")" fontconfig-2.15.0/fontconfig
	tar -C "$WORK/jdk-deps" -xf "$(fetch "$CUPS_URL" "$CUPS_SHA256")" cups-2.4.11/cups
	cp -r "$WORK/jdk-deps/fontconfig-2.15.0/fontconfig" "$dir/"
	cp "$WORK/jdk-deps/cups-2.4.11/cups"/*.h "$dir/cups/"
	rm -f "$dir/cups"/*-private.h "$dir/cups"/*-internal.h "$dir/cups/tls-darwin.h"
	echo "$dir"
}

JDK_OPTIONS=(
	--enable-headless-only --with-jvm-variants=server
	--with-native-debug-symbols=none --disable-warnings-as-errors --with-debug-level=release
	--with-freetype=bundled --with-zlib=bundled --with-libjpeg=bundled --with-giflib=bundled
	--with-libpng=bundled --with-lcms=bundled --with-harfbuzz=bundled
	--with-vendor-name=KosixOS --with-version-opt=kosix --without-version-pre
	--disable-precompiled-headers
)

build_host_jdk() {
	local src=$1 headers=$2 out=$WORK/jdk-host
	rm -rf "$out"
	mkdir -p "$out"
	(
		cd "$out"
		export PATH=$HOST_TOOLS:$PATH
		unset MAKEFLAGS MFLAGS MAKELEVEL
		bash "$src/configure" --with-boot-jdk="$BOOT_JDK" \
			--with-cups-include="$headers" --with-fontconfig-include="$headers" \
			"${JDK_OPTIONS[@]}" >/dev/null
		make jdk-image JOBS="$JOBS" >/dev/null
	)
	echo "$out/images/jdk"
}

build_jdk() {
	local src=$1 headers=$2 build_jdk=$3 out=$WORK/jdk-build
	rm -rf "$out"
	mkdir -p "$out"
	(
		cd "$out"
		export PATH=$ROOT/build/cross/bin:$HOST_TOOLS:$PATH
		unset MAKEFLAGS MFLAGS MAKELEVEL
		bash "$src/configure" \
			--openjdk-target=$TARGET --with-sysroot="$SYSROOT" \
			--with-boot-jdk="$BOOT_JDK" --with-build-jdk="$build_jdk" \
			--disable-jvm-feature-jfr --disable-jvm-feature-dtrace --disable-jvm-feature-shenandoahgc \
			--with-cups-include="$headers" --with-fontconfig-include="$headers" \
			"${JDK_OPTIONS[@]}" >/dev/null
		make images JOBS="$JOBS" >/dev/null
	)
	echo "$out/images/jdk"
}

install_jdk() {
	local src=$1 home=$STAGE$HOME_DIR
	rm -rf "$STAGE/usr/lib/jvm/java-25" "$home"
	mkdir -p "$home"
	cp -r "$src"/. "$home/"
	rm -rf "$home/jmods" "$home/lib/src.zip" "$home/man" "$home/demo"
	mkdir -p "$STAGE/etc/skel/.java/.userPrefs" "$STAGE/home/kosix/.java/.userPrefs"
}

install_launchers() {
	local out=$WORK/java-launcher
	mkdir -p "$out"
	$TARGET-gcc -O2 -Wall -Wextra -DJDK_HOME="\"$HOME_DIR\"" "$PORTS/archiwe/java/launcher.c" -o "$out/launcher"
	for name in $TOOLS $APPS; do
		install -Dm755 "$out/launcher" "$STAGE/usr/bin/$name"
	done
}

build_app() {
	local name=$1 main=$2 out=$WORK/java-apps/$1
	rm -rf "$out"
	mkdir -p "$out/classes"
	"$BOOT_JDK/bin/javac" --release 25 -d "$out/classes" "$APP_SOURCES/$name"/*.java
	printf 'Main-Class: %s\nEnable-Native-Access: ALL-UNNAMED\n' "$main" > "$out/manifest"
	"$BOOT_JDK/bin/jar" --create --file "$out/$name.jar" --manifest "$out/manifest" -C "$out/classes" .
	install -Dm644 "$out/$name.jar" "$STAGE/usr/share/java/$name.jar"
}

build() {
	check_boot_jdk
	host_zip
	local src headers
	src=$(unpack "$(fetch "$URL" "$SHA256")" "jdk27u-jdk-$VERSION-ga")
	overlay java "$src"
	headers=$(jdk_headers)
	install_jdk "$(build_jdk "$src" "$headers" "$(build_host_jdk "$src" "$headers")")"
	install_launchers
	build_app snake Snake
	build_app kalkulator Kalkulator
	build_app minecraft Minecraft
}
