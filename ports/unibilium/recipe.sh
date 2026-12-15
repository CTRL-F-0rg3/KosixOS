COMMIT=d72c3598e7ac5d1ebf86ee268b8b4ed95c0fa628
URL=https://github.com/neovim/unibilium/archive/$COMMIT.tar.gz
SHA256=9c4747c862ab5e3076dcf8fa8f0ea7a6b50f20ec5905618b9536655596797487

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" unibilium-$COMMIT)
	cross_env
	CFLAGS="$CFLAGS -I$src -DTERMINFO_DIRS=\"/usr/share/terminfo\""
	compile_archive "$src/libunibilium.a" "$src/obj" "$src"/{unibilium,uninames,uniutil}.c
	install -Dm644 "$src/libunibilium.a" "$SYSROOT/usr/lib/libunibilium.a"
	install -Dm644 "$src/unibilium.h" "$SYSROOT/usr/include/unibilium.h"
}
