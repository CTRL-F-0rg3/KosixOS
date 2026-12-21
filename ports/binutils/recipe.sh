VERSION=2.47
URL=https://ftp.gnu.org/gnu/binutils/binutils-$VERSION.tar.xz
SHA256=154ab23b60070e8f27013c22977f1129425d67d1e8acd6e13010e617811e4cff
CROSS=$ROOT/build/cross

build() {
	local src obj=$WORK/binutils-build
	src=$(unpack "$(fetch $URL $SHA256)" binutils-$VERSION)
	overlay binutils "$src"
	rm -rf "$obj"
	mkdir -p "$obj"
	cd "$obj"
	"$src/configure" --target=$TARGET --prefix="$CROSS" --with-sysroot="$SYSROOT" \
		--disable-nls --disable-werror --disable-gdb --disable-gdbserver --disable-sim \
		--disable-gprofng --enable-deterministic-archives >/dev/null
	make -j"$JOBS" >/dev/null
	make install >/dev/null
}
