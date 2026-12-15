VERSION=6.0.1
URL=https://github.com/msgpack/msgpack-c/archive/c-$VERSION.tar.gz
SHA256=58d5fe49d0ee2b374d60a61aabf8028b2c92004e6f11bff04e74b639fc8ad541

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" msgpack-c-c-$VERSION)
	cross_cmake "$src" "$src/build" -DMSGPACK_BUILD_TESTS=OFF -DMSGPACK_BUILD_EXAMPLES=OFF \
		-DMSGPACK_ENABLE_SHARED=OFF -DMSGPACK_ENABLE_STATIC=ON
}
