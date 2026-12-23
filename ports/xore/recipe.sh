# The xore compiler running inside KosixOS: the self-hosted compiler (submodule Xore-L)
# built by the host compiler for x86_64-unknown-kosix and linked with libLLVM.so from
# the llvm port. Inside the system it links programs with clang and ld.lld.
XORE_REPO=$ROOT/Xore-L
STAGE=$ROOT/build/root

# libLLVM.so needs libstdc++.so.6 and libgcc_s.so.1: take them from the cross toolchain
# (the same files the gcc port puts into the image), not from the sysroot.
linker_wrapper() {
	local file=$WORK/xore-cc
	printf '#!/bin/sh\nexec %s -Wl,-rpath-link,%s "$@"\n' "$TOOLS/bin/$TARGET-dynamic-gcc" "$ROOT/build/cross/$TARGET/lib" > "$file"
	chmod +x "$file"
	echo "$file"
}

build() {
	local host=$XORE_REPO/selfhost/build/xore out=$WORK/xore-kosix
	[ -e "$SYSROOT/usr/lib/libLLVM.so" ] || { log "najpierw: ports/build.sh llvm"; exit 1; }
	[ -x "$host" ] || "$XORE_REPO/bootstrap.sh" --quick
	rm -rf "$out"
	XORE_LIB="$XORE_REPO/lib" XORE_CC="$(linker_wrapper)" \
		"$host" build "$XORE_REPO/selfhost/main.xore" --target x86_64-unknown-kosix --out-dir "$out" >/dev/null
	install -Dm755 "$out/main" "$STAGE/usr/bin/xore"
	mkdir -p "$STAGE/usr/lib/xore"
	rm -rf "$STAGE/usr/lib/xore/core" "$STAGE/usr/lib/xore/std"
	cp -r "$XORE_REPO/lib/core" "$XORE_REPO/lib/std" "$STAGE/usr/lib/xore/"
	install -Dm644 "$XORE_REPO/docs/xore-manual.pdf" "$STAGE/usr/share/doc/xore/xore-manual.pdf"
}
