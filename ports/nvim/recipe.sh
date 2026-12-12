VERSION=0.10.4
URL=https://github.com/neovim/neovim/archive/refs/tags/v$VERSION.tar.gz
SHA256=10413265a915133f8a853dc757571334ada6e4f0aa15f4c4cc8cc48341186ca2
STAGE=$ROOT/build/root

build_host() {
	local src=$1 host=$2
	cmake -S "$src/cmake.deps" -B "$host/deps" -G Ninja -DCMAKE_BUILD_TYPE=Release >/dev/null
	cmake --build "$host/deps" >/dev/null
	cmake -S "$src" -B "$host/nvim" -G Ninja -DCMAKE_BUILD_TYPE=Release -DDEPS_PREFIX="$host/deps/usr" >/dev/null
	cmake --build "$host/nvim" --target nvim >/dev/null
}

build_cross() {
	local src=$1 host=$2 cross=$3
	cmake -S "$src" -B "$cross" -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DCMAKE_TOOLCHAIN_FILE="$TOOLS/lib/kosix.cmake" -DDEPS_PREFIX="$SYSROOT/usr" \
		-DPREFER_LUA=ON -DCOMPILE_LUA=OFF -DENABLE_LIBINTL=OFF -DENABLE_LIBICONV=OFF \
		-DLUA_PRG="$host/deps/usr/bin/luajit" -DLUA_GEN_PRG="$host/deps/usr/bin/luajit" \
		-DNLUA0_HOST="$host/nvim/lib/libnlua0.so" >/dev/null
	cmake --build "$cross" --target nvim_bin >/dev/null
}

install_runtime() {
	local src=$1 host=$2 cross=$3 runtime=$STAGE/usr/share/nvim/runtime
	install -Dm755 "$cross/bin/nvim" "$STAGE/usr/bin/nvim"
	strip "$STAGE/usr/bin/nvim"
	rm -rf "$runtime"
	mkdir -p "$(dirname "$runtime")"
	cp -r "$src/runtime" "$runtime"
	rm -rf "$runtime/tutor" "$runtime/CMakeLists.txt"
	cp "$host/nvim/runtime/doc/tags" "$runtime/doc/tags"
	install -Dm644 "$host/nvim/runtime/syntax/vim/generated.vim" "$runtime/syntax/vim/generated.vim"
}

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" neovim-$VERSION)
	overlay nvim "$src"
	build_host "$src" "$src/build-host"
	build_cross "$src" "$src/build-host" "$src/build-kosix"
	install_runtime "$src" "$src/build-host" "$src/build-kosix"
}
