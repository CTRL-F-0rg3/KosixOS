VERSION=6.5
URL=https://ftp.gnu.org/gnu/ncurses/ncurses-$VERSION.tar.gz
SHA256=136d91bc269a9a5785e5f9e980bc76ab57428f604ce3e5a5a90cebc767971cc6

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" ncurses-$VERSION)
	overlay ncurses "$src"
	cd "$src"
	cross_env
	./configure --host=x86_64-linux-musl --build="$(gcc -dumpmachine)" --prefix=/usr \
		--without-shared --without-debug --without-ada --without-cxx --without-cxx-binding --without-manpages \
		--without-progs --without-tests --without-pkg-config --disable-stripping --enable-widec --enable-overwrite \
		--disable-database --with-fallbacks=xterm-256color,xterm,vt100,linux --with-default-terminfo-dir=/usr/share/terminfo \
		BUILD_CC=gcc >/dev/null
	make -j"$JOBS" libs >/dev/null
	make DESTDIR="$SYSROOT" install.libs install.includes >/dev/null
	ln -sf libncursesw.a "$SYSROOT/usr/lib/libncurses.a"
	ln -sf libncursesw.a "$SYSROOT/usr/lib/libtinfo.a"
	ln -sf libncursesw.a "$SYSROOT/usr/lib/libcurses.a"
}
