#!/bin/sh
# Runs inside Alpine: copies a program's shared-library closure and the
# Mesa software GL stack into a KosixOS root.
set -e
BIN=$1
STAGE=$2
LIBDIR=$STAGE/usr/lib

closure() {
	for f in "$@"; do
		ldd "$f" 2>/dev/null | awk '/=>/ { print $3 } !/=>/ && /^\t\// { print $1 }'
	done | sort -u | grep -v -e '^/lib/ld-musl' -e '^/lib/libc.musl' -e 'libgcc_s.so'
}

copy() {
	for f in "$@"; do
		[ -e "$f" ] || continue
		install -Dm755 "$(readlink -f "$f")" "$LIBDIR/$(basename "$f")"
	done
}

MESA="$(ls /usr/lib/libEGL.so.1 /usr/lib/libGLESv2.so.2 /usr/lib/libGL.so.1 /usr/lib/libgbm.so.1 /usr/lib/libgallium-*.so /usr/lib/libglapi.so.0 2>/dev/null) $(ls /usr/lib/dri/*.so 2>/dev/null)"
FILES="$BIN $MESA"
LIBS=$(closure $FILES)
LIBS="$LIBS $(closure $LIBS)"
copy $LIBS $MESA
mkdir -p "$LIBDIR/dri"
for d in /usr/lib/dri/*.so; do [ -e "$d" ] && install -Dm755 "$(readlink -f "$d")" "$LIBDIR/dri/$(basename "$d")"; done
mkdir -p "$STAGE/usr/share/glvnd/egl_vendor.d" "$STAGE/etc/fonts"
cp -rL /usr/share/glvnd/egl_vendor.d/. "$STAGE/usr/share/glvnd/egl_vendor.d/" 2>/dev/null || true
cp -rL /etc/fonts/. "$STAGE/etc/fonts/"
echo "biblioteki: $(echo $LIBS | wc -w), Mesa: $(echo $MESA | wc -w)"
mkdir -p "$STAGE/etc/ssl/certs"
cp -L /etc/ssl/certs/ca-certificates.crt "$STAGE/etc/ssl/certs/ca-certificates.crt"
cp -L /etc/ssl/certs/ca-certificates.crt "$STAGE/etc/ssl/cert.pem"
mkdir -p "$STAGE/usr/share/fonts/noto"
for font in /usr/share/fonts/noto/*; do
	case "$(basename "$font")" in
	NotoSerifCJK* | *Display* | *UI-* | *Looped* | *Condensed* | *Semi* | *Extra* | *Light* | *Thin* | *Black* | *Medium*) ;;
	*-Regular.tt? | *-Bold.tt? | *-Italic.tt? | *-BoldItalic.tt? | NotoColorEmoji.ttf) cp -L "$font" "$STAGE/usr/share/fonts/noto/" ;;
	esac
done
