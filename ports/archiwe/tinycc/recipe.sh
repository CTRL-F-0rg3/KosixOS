COMMIT=79ba990875c3c316f8cd06672896063e38f40887
URL=https://github.com/TinyCC/tinycc/archive/$COMMIT.tar.gz
SHA256=2f79bd82c93b3c5f6423ccc8f5865ca3c9f5068b1b72c378245cbf23644d7313
STAGE=$ROOT/build/root

tcc_configure() {
	./configure --prefix=/usr --cpu=x86_64 --targetos=Kosix --config-musl --config-predefs=no --config-bcheck=no --config-backtrace=no \
		--sysincludepaths={B}/include:/usr/include --libpaths={B}:/usr/lib --crtprefix=/usr/lib \
		--elfinterp=/lib/ld-musl-x86_64.so.1 --tcc-switches=-static "$@" >/dev/null
}

build() {
	local archive src
	archive=$(fetch $URL $SHA256)
	src=$(unpack "$archive" tinycc-$COMMIT)
	overlay tinycc "$src"
	cd "$src"

	tcc_configure --cc=gcc
	make -j"$JOBS" tcc >/dev/null
	make -C lib TCC="$src/tcc -B$src -I$SYSROOT/usr/include" >/dev/null
	cp libtcc1.a "$BUILD/libtcc1.a"
	cp runmain.o "$BUILD/runmain.o"

	make clean >/dev/null
	tcc_configure --cc=$TARGET-gcc --ar=ar --extra-ldflags=-static
	make -j"$JOBS" tcc >/dev/null

	install -Dm755 tcc "$STAGE/usr/bin/tcc"
	rm -f "$STAGE/usr/bin/cc"
	cp tcc "$STAGE/usr/bin/cc"
	install -Dm644 "$BUILD/libtcc1.a" "$STAGE/usr/lib/tcc/libtcc1.a"
	install -Dm644 "$BUILD/runmain.o" "$STAGE/usr/lib/tcc/runmain.o"
	mkdir -p "$STAGE/usr/lib/tcc/include"
	cp include/*.h "$STAGE/usr/lib/tcc/include/"
	mkdir -p "$STAGE/usr/include" "$STAGE/usr/lib"
	cp -a "$SYSROOT/usr/include/." "$STAGE/usr/include/"
	for f in crt1.o crti.o crtn.o libc.a libm.a libpthread.a libdl.a librt.a libutil.a; do
		cp "$SYSROOT/usr/lib/$f" "$STAGE/usr/lib/"
	done
}
