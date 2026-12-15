VERSION=7.1.1
URL=https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz
SHA256=733984395e0dbbe5c046abda2dc49a5544e7e0e1e2366bba849222ae9e3a03b1

DECODERS=h264,hevc,mpeg4,mpeg2video,mpeg1video,mjpeg,vp8,vp9,av1,theora,aac,mp3,mp2,opus,vorbis,flac,ac3,pcm_s16le,pcm_s24le,pcm_f32le
PARSERS=h264,hevc,mpeg4video,mpegvideo,mjpeg,vp8,vp9,av1,aac,mpegaudio,opus,vorbis,flac,ac3

build() {
	local archive src
	archive=$(fetch $URL $SHA256)
	src=$(unpack "$archive" ffmpeg-$VERSION)
	overlay ffmpeg "$src"
	cd "$src"
	./configure --prefix=/usr --enable-cross-compile --target-os=linux --arch=x86_64 \
		--cc=$TARGET-gcc --cxx=$TARGET-g++ --ar=ar --ranlib=ranlib --nm=nm --strip=strip \
		--pkg-config=false --enable-pic --enable-static --disable-shared \
		--disable-programs --disable-doc --disable-network --disable-autodetect \
		--disable-everything --disable-avdevice --disable-avfilter --disable-postproc \
		--enable-decoder=$DECODERS --enable-parser=$PARSERS --enable-swscale --enable-swresample >/dev/null
	make -j"$JOBS" >/dev/null
	make DESTDIR="$SYSROOT" install >/dev/null
	for pc in "$SYSROOT"/usr/lib/pkgconfig/lib{avcodec,avutil,swscale,swresample,avformat}.pc; do
		[ -f "$pc" ] && sed -i "s|^prefix=.*|prefix=$SYSROOT/usr|" "$pc"
	done
}
