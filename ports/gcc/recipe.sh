VERSION=16.2.0
URL=https://ftp.gnu.org/gnu/gcc/gcc-$VERSION/gcc-$VERSION.tar.xz
SHA256=e6738e29597f733270731aa90600f37ffdc045079dfc27ec7e8192cc81085c3e
CROSS=$ROOT/build/cross

build() {
	local src obj=$WORK/gcc-build
	[ -x "$CROSS/bin/$TARGET-ld" ] || { log "najpierw: ports/build.sh binutils"; exit 1; }
	[ -f "$SYSROOT/usr/lib/libc.so" ] || { log "najpierw: ports/build.sh musl"; exit 1; }
	src=$(unpack "$(fetch $URL $SHA256)" gcc-$VERSION)
	overlay gcc "$src"
	rm -rf "$obj"
	mkdir -p "$obj"
	cd "$obj"
	PATH=$CROSS/bin:$PATH "$src/configure" --target=$TARGET --prefix="$CROSS" --with-sysroot="$SYSROOT" \
		--enable-languages=c,c++ --enable-shared --enable-threads=posix --enable-tls \
		--enable-__cxa_atexit --enable-initfini-array --disable-multilib --disable-nls \
		--disable-bootstrap --disable-werror --disable-libsanitizer --disable-libssp \
		--disable-libquadmath --disable-libvtv --disable-libstdcxx-pch >/dev/null
	PATH=$CROSS/bin:$PATH make -j"$JOBS" >/dev/null
	PATH=$CROSS/bin:$PATH make install-strip >/dev/null
	install_runtime
}

install_runtime() {
	local lib=$CROSS/$TARGET/lib64 root=$ROOT/build/root/usr/lib
	[ -d "$lib" ] || lib=$CROSS/$TARGET/lib
	mkdir -p "$root"
	cp -a "$lib"/libstdc++.so* "$lib"/libgcc_s.so* "$root/"
	[ ! -e "$lib/libatomic.so.1" ] || cp -a "$lib"/libatomic.so* "$root/"
	rm -f "$root"/*.py
}
