LIBKOSIX=$ROOT/userspace/archiwe/c/libkosix
GAMES=$ROOT/userspace/archiwe/c/games
STAGE=$ROOT/build/root
CFLAGS_COMMON="-O2 -Wall -Wextra -I$LIBKOSIX/include -iquote $ROOT/kernel/include"
CXXFLAGS_COMMON="$CFLAGS_COMMON -std=c++20 -fno-exceptions -fno-rtti -fno-threadsafe-statics"

build_library() {
	local out=$WORK/libkosix
	rm -rf "$out"
	mkdir -p "$out"
	for src in "$LIBKOSIX"/src/*.c; do
		$TARGET-gcc $CFLAGS_COMMON -c "$src" -o "$out/$(basename "$src" .c).o"
	done
	ar rcs "$out/libkosix.a" "$out"/*.o
	# shared copy for languages that call C through an FFI (Java FFM)
	mkdir -p "$out/pic"
	for src in "$LIBKOSIX"/src/*.c; do
		$TARGET-dynamic-gcc $CFLAGS_COMMON -fPIC -c "$src" -o "$out/pic/$(basename "$src" .c).o"
	done
	$TARGET-dynamic-gcc -shared "$out"/pic/*.o -o "$out/libkosix.so"
	install -Dm755 "$out/libkosix.so" "$STAGE/usr/lib/libkosix.so"
	for dest in "$SYSROOT" "$STAGE"; do
		install -Dm644 "$out/libkosix.a" "$dest/usr/lib/libkosix.a"
		mkdir -p "$dest/usr/include/kosix"
		cp "$LIBKOSIX"/include/kosix/* "$dest/usr/include/kosix/"
	done
}

build_cxx_program() {
	local name=$1 dir=$2 out=$WORK/$1
	rm -rf "$out"
	mkdir -p "$out"
	for src in "$dir"/*.cpp; do
		$TARGET-g++ $CXXFLAGS_COMMON -c "$src" -o "$out/$(basename "$src" .cpp).o"
	done
	$TARGET-g++ "$out"/*.o -o "$out/$name" -lkosix -lm
	install -Dm755 "$out/$name" "$STAGE/usr/bin/$name"
}

build() {
	build_library
	build_cxx_program krypta "$GAMES/krypta"
}
