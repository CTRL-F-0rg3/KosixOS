CROSS=$ROOT/build/cross

# Short names used by the port recipes: x86_64-kosix-gcc links statically,
# x86_64-kosix-dynamic-gcc against ld-musl. Both run the real x86_64-kosix
# compiler from ports/gcc.
build() {
	local bin=$TOOLS/bin tool real
	[ -x "$CROSS/bin/$TARGET-gcc" ] || { log "najpierw: ports/build.sh binutils gcc"; exit 1; }
	mkdir -p "$bin" "$TOOLS/lib/cmake"
	rm -f "$TOOLS/lib/kosix.specs" "$TOOLS/lib/kosix-dynamic.specs"
	for tool in gcc cc g++ c++; do
		real=$TARGET-gcc
		case $tool in g++|c++) real=$TARGET-g++ ;; esac
		wrapper "$bin/$TARGET-$tool" "$CROSS/bin/$real" -static
		wrapper "$bin/$TARGET-dynamic-$tool" "$CROSS/bin/$real"
	done
	for tool in ar ranlib strip nm objcopy objdump readelf ld as; do
		ln -sf "$CROSS/bin/$TARGET-$tool" "$bin/$TARGET-$tool"
	done
	cp "$("$CROSS/bin/$TARGET-gcc" -print-file-name=libgcc_eh.a)" "$SYSROOT/usr/lib/libunwind.a"
	sed -e "s|@SYSROOT@|$SYSROOT|g" -e "s|@TOOLS@|$TOOLS|g" -e "s|@CROSS@|$CROSS|g" \
		"$PORTS/toolchain/kosix.cmake.in" > "$TOOLS/lib/kosix.cmake"
	cp -r "$PORTS/toolchain/cmake/." "$TOOLS/lib/cmake/"
}

wrapper() {
	local path=$1 compiler=$2 mode=${3:-}
	printf '#!/bin/sh\nexec %s %s "$@"\n' "$compiler" "$mode" > "$path"
	chmod +x "$path"
}
