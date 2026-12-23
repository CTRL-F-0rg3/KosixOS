SYS=$ROOT/userspace/archiwe/sys/cpp
FONTS=$ROOT/userspace/assets/fonts
LIBKOSIX_INCLUDE=$ROOT/userspace/archiwe/c/libkosix/include
STAGE=$ROOT/build/root
CXXFLAGS_SYS="-std=c++20 -O2 -Wall -Wextra -fno-exceptions -fno-rtti -fno-threadsafe-statics -I$SYS/include -I$LIBKOSIX_INCLUDE"

build_library() {
	local out=$WORK/sys
	rm -rf "$out"
	mkdir -p "$out"
	for src in "$SYS"/src/*.cpp; do
		$TARGET-g++ $CXXFLAGS_SYS -c "$src" -o "$out/$(basename "$src" .cpp).o"
	done
	ar rcs "$out/libsys.a" "$out"/*.o
	for dest in "$SYSROOT" "$STAGE"; do
		install -Dm644 "$out/libsys.a" "$dest/usr/lib/libsys.a"
		mkdir -p "$dest/usr/include/sys"
		cp "$SYS"/include/sys/*.hpp "$dest/usr/include/sys/"
	done
	mkdir -p "$STAGE/usr/share/fonts"
	cp "$FONTS"/*.ttf "$STAGE/usr/share/fonts/"
}

build_program() {
	local name=$1 out=$WORK/sys-$1
	rm -rf "$out"
	mkdir -p "$out"
	$TARGET-g++ $CXXFLAGS_SYS -c "$SYS/demo/$name.cpp" -o "$out/$name.o"
	$TARGET-g++ "$out/$name.o" -o "$out/$name" -L"$WORK/sys" -lsys -lkosix -lm
	install -Dm755 "$out/$name" "$STAGE/usr/bin/$name"
}

build() {
	build_library
	build_program sysgallery
}
