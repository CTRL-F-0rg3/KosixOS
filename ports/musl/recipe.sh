VERSION=1.2.5
URL=https://musl.libc.org/releases/musl-$VERSION.tar.gz
SHA256=a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" musl-$VERSION)
	rm -f "$src"/src/process/x86_64/vfork.s \
		"$src"/src/thread/x86_64/clone.s \
		"$src"/src/thread/x86_64/__unmapself.s \
		"$src"/src/thread/x86_64/__set_thread_area.s \
		"$src"/src/thread/x86_64/syscall_cp.s \
		"$src"/src/signal/x86_64/restore.s
	overlay musl "$src"
	cd "$src"
	CC=gcc AR=ar RANLIB=ranlib CFLAGS="-O2 -pipe -fno-stack-protector" ./configure --prefix=/usr --syslibdir=/lib --target=x86_64 --enable-shared --disable-wrapper >/dev/null
	make -j"$JOBS" >/dev/null
	make DESTDIR="$SYSROOT" install >/dev/null
	install -Dm755 lib/libc.so "$ROOT/build/root/lib/ld-musl-x86_64.so.1"
	install -Dm755 lib/libc.so "$ROOT/build/root/usr/lib/libc.so"
}
