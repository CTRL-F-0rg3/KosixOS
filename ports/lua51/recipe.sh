VERSION=5.1.5
URL=https://www.lua.org/ftp/lua-$VERSION.tar.gz
SHA256=2640fc56a795f29d28ef15e13c34a47e223960b0240e8cb0a82d9b0738695333

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" lua-$VERSION)
	cross_env
	make -C "$src/src" liblua.a lua CC="$CC" MYCFLAGS="-DLUA_USE_POSIX" AR="ar rcu" RANLIB=ranlib >/dev/null
	install -Dm644 "$src/src/liblua.a" "$SYSROOT/usr/lib/liblua5.1.a"
	install -Dm755 "$src/src/lua" "$ROOT/build/root/usr/bin/lua"
	$STRIP "$ROOT/build/root/usr/bin/lua"
	mkdir -p "$SYSROOT/usr/include/lua5.1"
	cp "$src"/src/{lua.h,luaconf.h,lualib.h,lauxlib.h} "$src/etc/lua.hpp" "$SYSROOT/usr/include/lua5.1/"
}
