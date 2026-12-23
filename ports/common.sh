set -eu

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PORTS=$ROOT/ports
BUILD=$ROOT/build/ports
SRC=$BUILD/src
WORK=$BUILD/work
SYSROOT=$ROOT/build/sysroot
TOOLS=$ROOT/build/toolchain
TARGET=x86_64-kosix
JOBS=$(nproc)

export PATH=$TOOLS/bin:$PATH

log() {
	printf '\033[1;36m[ports]\033[0m %s\n' "$*" >&2
}

# Directory of a port: ports/<name>, or ports/archiwe/<name> for archived ones.
port_dir() {
	local dir
	for dir in "$PORTS/$1" "$PORTS/archiwe/$1"; do
		[ -d "$dir" ] && { echo "$dir"; return; }
	done
	return 1
}

fetch() {
	local url=$1 sum=$2 file=$SRC/$(basename "$1")
	mkdir -p "$SRC"
	if [ ! -f "$file" ]; then
		log "pobieranie $url"
		curl -fsSL --retry 3 -o "$file.part" "$url"
		mv "$file.part" "$file"
	fi
	if ! echo "$sum  $file" | sha256sum -c --quiet -; then
		log "zła suma kontrolna: $file"
		rm -f "$file"
		exit 1
	fi
	echo "$file"
}

unpack() {
	local archive=$1 dir=$2
	rm -rf "$WORK/$dir"
	mkdir -p "$WORK"
	tar -C "$WORK" -xf "$archive"
	echo "$WORK/$dir"
}

overlay() {
	local name=$1 dest=$2 port
	port=$(port_dir "$name")
	if [ -d "$port/overlay" ]; then
		cp -a "$port/overlay/." "$dest/"
	fi
	if [ -d "$port/patches" ]; then
		for p in "$port/patches"/*.patch; do
			[ -e "$p" ] || continue
			log "łatka $(basename "$p")"
			patch -d "$dest" -p1 --forward --quiet < "$p"
		done
	fi
}

cross_env() {
	export CC=$TARGET-gcc
	export AR=ar
	export RANLIB=ranlib
	export STRIP=strip
	export PKG_CONFIG=false
	export CFLAGS="-O2 -pipe"
}

cross_cmake() {
	local src=$1 dir=$2
	shift 2
	cmake -S "$src" -B "$dir" -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DCMAKE_TOOLCHAIN_FILE="$TOOLS/lib/kosix.cmake" "$@" >/dev/null
	cmake --build "$dir" >/dev/null
	DESTDIR="$SYSROOT" cmake --install "$dir" >/dev/null
}

compile_archive() {
	local archive=$1 objdir=$2
	shift 2
	mkdir -p "$objdir"
	local file
	for file in "$@"; do
		$CC $CFLAGS -c "$file" -o "$objdir/$(basename "${file%.c}").o"
	done
	ar rcs "$archive" "$objdir"/*.o
}

stamp() {
	mkdir -p "$BUILD/stamps"
	touch "$BUILD/stamps/$1"
}

built() {
	[ -f "$BUILD/stamps/$1" ]
}
