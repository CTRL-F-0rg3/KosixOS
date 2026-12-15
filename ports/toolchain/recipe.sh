build() {
	local gcc_inc gcc_lib bin=$TOOLS/bin
	gcc_inc=$(gcc -print-file-name=include)
	gcc_lib=$(dirname "$(gcc -print-libgcc-file-name)")
	mkdir -p "$bin" "$TOOLS/lib"
	sed -e "s|@SYSROOT@|$SYSROOT|g" -e "s|@GCCINC@|$gcc_inc|g" -e "s|@GCCLIB@|$gcc_lib|g" \
		"$PORTS/toolchain/kosix.specs.in" > "$TOOLS/lib/kosix.specs"
	sed -e "s|@SYSROOT@|$SYSROOT|g" -e "s|@GCCINC@|$gcc_inc|g" -e "s|@GCCLIB@|$gcc_lib|g" \
		"$PORTS/toolchain/kosix-dynamic.specs.in" > "$TOOLS/lib/kosix-dynamic.specs"
	sed -e "s|@SYSROOT@|$SYSROOT|g" -e "s|@TOOLS@|$TOOLS|g" \
		"$PORTS/toolchain/kosix.cmake.in" > "$TOOLS/lib/kosix.cmake"
	for tool in gcc cc c++ g++; do
		local real=gcc
		case $tool in c++|g++) real=g++ ;; esac
		cat > "$bin/$TARGET-$tool" <<SH
#!/bin/sh
exec $real -specs "$TOOLS/lib/kosix.specs" -D__kosix__ -static -no-pie -fno-pie "\$@"
SH
		chmod +x "$bin/$TARGET-$tool"
		cat > "$bin/$TARGET-dynamic-$tool" <<SH
#!/bin/sh
exec $real -specs "$TOOLS/lib/kosix-dynamic.specs" -D__kosix__ -no-pie -fno-pie "\$@"
SH
		chmod +x "$bin/$TARGET-dynamic-$tool"
	done
	cp "$(gcc -print-file-name=libgcc_eh.a)" "$SYSROOT/usr/lib/libunwind.a"
	for tool in ar ranlib strip nm objcopy objdump readelf ld; do
		ln -sf "$(command -v $tool)" "$bin/$TARGET-$tool"
	done
}
