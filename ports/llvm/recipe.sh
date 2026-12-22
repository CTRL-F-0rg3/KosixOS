VERSION=23.1.5
URL=https://github.com/llvm/llvm-project/releases/download/llvmorg-$VERSION/llvm-project-$VERSION.src.tar.xz
SHA256=fb50b1eac93ddeb3aa8dab4cfe324dff74f4a9c2bdee6160c9e36188f8d06a6e
STAGE=$ROOT/build/root
CROSS=$ROOT/build/cross
GCC_VERSION=16.2.0

# clang (Kosix toolchain) looks for crtbegin*.o, libgcc.a and libstdc++ headers
# under <sysroot>/usr/lib/gcc/x86_64-kosix/<version> and <sysroot>/usr/include/c++.
install_gcc_runtime() {
	local dest=$1 gcc_lib=$CROSS/lib/gcc/$TARGET/$GCC_VERSION
	mkdir -p "$dest/usr/lib/gcc/$TARGET/$GCC_VERSION" "$dest/usr/include/c++"
	cp "$gcc_lib"/crt*.o "$gcc_lib"/libgcc.a "$gcc_lib"/libgcc_eh.a "$dest/usr/lib/gcc/$TARGET/$GCC_VERSION/"
	cp "$CROSS/$TARGET/lib/libstdc++.a" "$CROSS/$TARGET/lib/libsupc++.a" "$dest/usr/lib/"
	rm -rf "$dest/usr/include/c++/$GCC_VERSION"
	cp -r "$CROSS/$TARGET/include/c++/$GCC_VERSION" "$dest/usr/include/c++/"
}

# libLLVM.so is a shared library, so the compilers must not force -static.
dynamic_toolchain_file() {
	local file=$WORK/kosix-dynamic.cmake
	sed -e "s|bin/$TARGET-gcc|bin/$TARGET-dynamic-gcc|" -e "s|bin/$TARGET-g++|bin/$TARGET-dynamic-g++|" \
		"$TOOLS/lib/kosix.cmake" > "$file"
	echo "$file"
}

# All targets, like the host LLVM: xore initializes every LLVM target and can
# cross-compile from inside KosixOS. C programs linked against libLLVM.so (gcc, not g++)
# need -rpath-link to find its libstdc++.so.6 dependency.
configure_llvm() {
	local src=$1 dir=$2
	cmake -S "$src/llvm" -B "$dir" -G Ninja \
		-DCMAKE_BUILD_TYPE=Release \
		-DCMAKE_TOOLCHAIN_FILE="$(dynamic_toolchain_file)" \
		-DCMAKE_INSTALL_PREFIX=/usr \
		-DLLVM_ENABLE_PROJECTS="clang;lld" \
		-DLLVM_TARGETS_TO_BUILD=all \
		-DLLVM_HOST_TRIPLE=x86_64-unknown-kosix \
		-DLLVM_DEFAULT_TARGET_TRIPLE=x86_64-unknown-kosix \
		-DLLVM_BUILD_LLVM_DYLIB=ON \
		-DLLVM_LINK_LLVM_DYLIB=ON \
		-DLLVM_INCLUDE_TESTS=OFF \
		-DLLVM_INCLUDE_EXAMPLES=OFF \
		-DLLVM_INCLUDE_BENCHMARKS=OFF \
		-DLLVM_INCLUDE_DOCS=OFF \
		-DLLVM_ENABLE_ZLIB=OFF \
		-DLLVM_ENABLE_ZSTD=OFF \
		-DLLVM_ENABLE_LIBXML2=OFF \
		-DLLVM_ENABLE_LIBEDIT=OFF \
		-DLLVM_ENABLE_LIBPFM=OFF \
		-DLLVM_ENABLE_TERMINFO=OFF \
		-DLLVM_PARALLEL_LINK_JOBS=1 \
		-DLLVM_APPEND_VC_REV=OFF \
		-DCMAKE_EXE_LINKER_FLAGS="-Wl,-rpath-link,$CROSS/$TARGET/lib" \
		-DCLANG_ENABLE_STATIC_ANALYZER=OFF \
		-DCLANG_PLUGIN_SUPPORT=OFF \
		-DCLANG_DEFAULT_RTLIB=libgcc \
		-DCLANG_DEFAULT_CXX_STDLIB=libstdc++
}

build() {
	local src dir=$WORK/llvm-build
	src=$(unpack "$(fetch "$URL" "$SHA256")" llvm-project-$VERSION.src)
	overlay llvm "$src"
	install_gcc_runtime "$SYSROOT"
	install_gcc_runtime "$STAGE"
	configure_llvm "$src" "$dir"
	cmake --build "$dir"
	DESTDIR="$STAGE" cmake --install "$dir" --strip >/dev/null
	DESTDIR="$SYSROOT" cmake --install "$dir" >/dev/null
	ln -sf clang++ "$STAGE/usr/bin/c++"
	ln -sf ld.lld "$STAGE/usr/bin/ld"
}
