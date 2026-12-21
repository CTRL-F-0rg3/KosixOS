LIBKOSIX=$ROOT/userspace/c/libkosix
GAMES=$ROOT/userspace/c/games
TESTS=$ROOT/userspace/c/tests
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

build_c_test() {
	local name=$1 out=$WORK/tests
	mkdir -p "$out"
	$TARGET-gcc -O2 -Wall -Wextra "$TESTS/$name.c" -o "$out/test-$name" -lpthread
	install -Dm755 "$out/test-$name" "$STAGE/usr/bin/test-$name"
}

build_cxx_test() {
	local out=$WORK/tests
	mkdir -p "$out"
	$TARGET-g++ -O2 -Wall -Wextra -std=c++20 "$TESTS/cxx.cpp" -o "$out/test-cxx" -pthread
	$TARGET-dynamic-g++ -O2 -Wall -Wextra -std=c++20 "$TESTS/cxx.cpp" -o "$out/test-cxx-dynamic" -pthread
	install -Dm755 "$out/test-cxx" "$STAGE/usr/bin/test-cxx"
	install -Dm755 "$out/test-cxx-dynamic" "$STAGE/usr/bin/test-cxx-dynamic"
}

build_dynamic_test() {
	local dir=$TESTS/dynamic out=$WORK/tests/dynamic
	mkdir -p "$out"
	$TARGET-dynamic-gcc -O2 -fPIC -shared "$dir/greet.c" -o "$out/libkosix-greet.so"
	$TARGET-dynamic-gcc -O2 -fPIC -shared "$dir/plugin.c" -o "$out/libkosix-plugin.so"
	$TARGET-dynamic-gcc -O2 "$dir/main.c" -o "$out/test-dynamic" -L"$out" -lkosix-greet
	install -Dm755 "$out/libkosix-greet.so" "$STAGE/usr/lib/libkosix-greet.so"
	install -Dm755 "$out/libkosix-plugin.so" "$STAGE/usr/lib/libkosix-plugin.so"
	install -Dm755 "$out/test-dynamic" "$STAGE/usr/bin/test-dynamic"
}

build() {
	build_library
	build_cxx_program krypta "$GAMES/krypta"
	build_c_test threads
	build_c_test pipes
	build_c_test fork
	build_c_test signals
	build_c_test net
	build_c_test cputime
	build_dynamic_test
	build_cxx_test
}
