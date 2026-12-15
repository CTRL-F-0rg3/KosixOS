VERSION=1.48.0-2
URL=https://github.com/luvit/luv/releases/download/$VERSION/luv-$VERSION.tar.gz
SHA256=2c3a1ddfebb4f6550293a40ee789f7122e97647eede51511f57203de48c03b7a

build() {
	local src compat
	src=$(unpack "$(fetch $URL $SHA256)" luv-$VERSION)
	compat=$src/deps/lua-compat-5.3
	cross_env
	CFLAGS="$CFLAGS -I$SYSROOT/usr/include/lua5.1 -I$compat/c-api -DLUA_COMPAT_APIINTCASTS"
	compile_archive "$src/libluv.a" "$src/obj" "$src/src/luv.c" "$compat/c-api/compat-5.3.c"
	install -Dm644 "$src/libluv.a" "$SYSROOT/usr/lib/libluv.a"
	mkdir -p "$SYSROOT/usr/include/luv"
	cp "$src"/src/*.h "$SYSROOT/usr/include/luv/"
}
