VERSION=0.22.6
URL=https://github.com/tree-sitter/tree-sitter/archive/v$VERSION.tar.gz
SHA256=e2b687f74358ab6404730b7fb1a1ced7ddb3780202d37595ecd7b20a8f41861f

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" tree-sitter-$VERSION)
	cross_env
	CFLAGS="$CFLAGS -std=c11 -D_DEFAULT_SOURCE -I$src/lib/include -I$src/lib/src"
	compile_archive "$src/libtree-sitter.a" "$src/obj" "$src/lib/src/lib.c"
	install -Dm644 "$src/libtree-sitter.a" "$SYSROOT/usr/lib/libtree-sitter.a"
	mkdir -p "$SYSROOT/usr/include/tree_sitter"
	cp "$src"/lib/include/tree_sitter/*.h "$SYSROOT/usr/include/tree_sitter/"
}
