VERSION=1.1.0
URL=https://github.com/neovim/deps/raw/d495ee6f79e7962a53ad79670cb92488abe0b9b4/opt/lpeg-$VERSION.tar.gz
SHA256=4b155d67d2246c1ffa7ad7bc466c1ea899bbc40fef0257cc9c03cecbaed4352a

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" lpeg-$VERSION)
	cross_env
	CFLAGS="$CFLAGS -I$SYSROOT/usr/include/lua5.1"
	compile_archive "$src/liblpeg.a" "$src/obj" "$src"/lp*.c
	install -Dm644 "$src/liblpeg.a" "$SYSROOT/usr/lib/liblpeg.a"
}
