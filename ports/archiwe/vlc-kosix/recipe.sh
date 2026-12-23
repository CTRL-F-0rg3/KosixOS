# VLC from the KosixOS fork, with the KosixOS audio and video outputs.
# The fork is a SHA-1 repository and KosixOS a SHA-256 one, so git cannot
# keep it as a submodule: the recipe pins a commit instead. A local clone
# in ports/vlc is used when present; set VLC_REV to build another commit.

FORK=https://github.com/CTRL-F-0rg3/vlc.git
REV=${VLC_REV:-d66d489aeb22029b3513313c5199dcdf7290ad83}
LIBKOSIX=$ROOT/userspace/archiwe/c/libkosix
STAGE=$ROOT/build/root

fork_checkout() {
	local repo=$PORTS/vlc
	if [ ! -d "$repo/.git" ]; then
		repo=$SRC/vlc
		[ -d "$repo/.git" ] || git clone --quiet "$FORK" "$repo"
	fi
	git -C "$repo" cat-file -e "$REV^{commit}" 2>/dev/null || git -C "$repo" fetch --quiet origin
	echo "$repo"
}

export_tree() {
	local repo=$1 dest=$WORK/vlc
	rm -rf "$dest"
	mkdir -p "$dest"
	git -C "$repo" archive "$REV" | tar -x -C "$dest"
	echo "$dest"
}

# The plugins are shared objects, so they need a position-independent libkosix.
build_libkosix_pic() {
	local out=$WORK/libkosix-pic
	rm -rf "$out"
	mkdir -p "$out"
	for src in "$LIBKOSIX"/src/*.c; do
		$TARGET-gcc -O2 -fPIC -I"$LIBKOSIX/include" -c "$src" -o "$out/$(basename "$src" .c).o"
	done
	ar rcs "$out/libkosix_pic.a" "$out"/*.o
	echo "$out"
}

register_modules() {
	local src=$1 pic=$2
	cat >> "$src/modules/video_output/meson.build" <<EOF

vlc_modules += {
    'name' : 'kosix_vout',
    'sources' : files('kosix.c'),
    'include_directories' : include_directories('$LIBKOSIX/include'),
    'link_args' : ['$pic/libkosix_pic.a'],
    'plugin_dir' : 'video_output',
}
EOF
	cat >> "$src/modules/audio_output/meson.build" <<EOF

vlc_modules += {
    'name' : 'kosix_aout',
    'sources' : files('kosix.c'),
    'plugin_dir' : 'audio_output',
}
EOF
}

cross_file() {
	local file=$WORK/kosix-meson.ini
	cat > "$file" <<EOF
[binaries]
c = '$TOOLS/bin/$TARGET-dynamic-gcc'
cpp = '$TOOLS/bin/$TARGET-dynamic-g++'
ar = 'ar'
strip = 'strip'
pkg-config = 'pkg-config'

[properties]
sys_root = '$SYSROOT'
pkg_config_libdir = '$SYSROOT/usr/lib/pkgconfig'

[built-in options]
c_args = ['-fPIC']
cpp_args = ['-fPIC']

[host_machine]
system = 'linux'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
EOF
	echo "$file"
}

build() {
	local repo src pic
	built ffmpeg || { log "vlc-kosix potrzebuje portu ffmpeg"; exit 1; }
	repo=$(fork_checkout)
	src=$(export_tree "$repo")
	overlay vlc-kosix "$src"
	pic=$(build_libkosix_pic)
	register_modules "$src" "$pic"

	rm -rf "$WORK/vlc-build"
	meson setup "$WORK/vlc-build" "$src" --cross-file "$(cross_file)" \
		--prefix=/usr --buildtype=release -Dauto_features=disabled \
		-Dvlc=true -Davcodec=enabled -Dswscale=enabled \
		-Dstream_outputs=false -Dvideolan_manager=false -Daddon_manager=false >/dev/null
	meson compile -C "$WORK/vlc-build" >/dev/null
	DESTDIR="$STAGE" meson install -C "$WORK/vlc-build" --no-rebuild >/dev/null
	rm -rf "$STAGE/usr/include/vlc" "$STAGE/usr/lib/pkgconfig/libvlc.pc"
}
