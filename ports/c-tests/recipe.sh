# Test programs of the C library and the C++ runtime (userspace/c/tests), installed as test-*.
TESTS=$ROOT/userspace/c/tests
STAGE=$ROOT/build/root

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
	build_c_test threads
	build_c_test pipes
	build_c_test fork
	build_c_test signals
	build_c_test net
	build_c_test cputime
	build_dynamic_test
	build_cxx_test
}
