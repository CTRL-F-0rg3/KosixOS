VERSION=1.48.0
URL=https://github.com/libuv/libuv/archive/v$VERSION.tar.gz
SHA256=8c253adb0f800926a6cbd1c6576abae0bc8eb86a4f891049b72f9e5b7dc58f33

SOURCES=(
	fs-poll idna inet random strscpy strtok thread-common threadpool timer uv-common
	uv-data-getter-setters version
	unix/async unix/core unix/dl unix/fs unix/getaddrinfo unix/getnameinfo unix/loop-watcher
	unix/loop unix/pipe unix/poll unix/process unix/random-devurandom unix/signal unix/stream
	unix/tcp unix/thread unix/tty unix/udp
	unix/no-fsevents unix/no-proctitle unix/posix-hrtime unix/posix-poll unix/kosix
)

build() {
	local src out unit
	src=$(unpack "$(fetch $URL $SHA256)" libuv-$VERSION)
	overlay libuv "$src"
	out=$src/obj
	mkdir -p "$out"
	cross_env
	for unit in "${SOURCES[@]}"; do
		$CC $CFLAGS -U__linux__ -U__linux -Ulinux -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 \
			-I"$src/include" -I"$src/src" -c "$src/src/$unit.c" -o "$out/${unit//\//_}.o"
	done
	ar rcs "$out/libuv.a" "$out"/*.o
	install -Dm644 "$out/libuv.a" "$SYSROOT/usr/lib/libuv.a"
	cp -r "$src/include/." "$SYSROOT/usr/include/"
}
