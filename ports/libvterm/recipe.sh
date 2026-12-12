COMMIT=0a15c6e983b0db7ef8276e0792414a805d01bdaf
URL=https://github.com/neovim/libvterm/archive/$COMMIT.tar.gz
SHA256=c4683e7a2d71c04781fd0ab7719a94202800e97a9e091514c16983bb732b0fa7

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" libvterm-$COMMIT)
	cross_env
	CFLAGS="$CFLAGS -std=c99 -D_XOPEN_SOURCE=700 -I$src/include -I$src/src"
	compile_archive "$src/libvterm.a" "$src/obj" "$src"/src/*.c
	install -Dm644 "$src/libvterm.a" "$SYSROOT/usr/lib/libvterm.a"
	cp "$src"/include/*.h "$SYSROOT/usr/include/"
}
