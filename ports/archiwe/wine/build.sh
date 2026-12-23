#!/bin/sh
# Wine (Alpine's musl build, new WoW64: 64- and 32-bit Windows programs on
# 64-bit Unix libraries only) staged into the image.
set -e
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
STAGE=$ROOT/build/root
ALPINE=$ROOT/build/alpine

"$ROOT/ports/archiwe/servo/alpine.sh" "apk add wine >/dev/null 2>&1; apk info -e wine >/dev/null"

rm -rf "$STAGE/usr/lib/wine" "$STAGE/usr/share/wine"
mkdir -p "$STAGE/usr/lib" "$STAGE/usr/share" "$STAGE/usr/bin"
cp -a "$ALPINE/usr/lib/wine" "$STAGE/usr/lib/wine"
# The preloader is a static Linux program making raw system calls; without
# it the loader starts Wine directly.
rm -f "$STAGE/usr/lib/wine/x86_64-unix/wine-preloader"
cp -a "$ALPINE/usr/share/wine" "$STAGE/usr/share/wine"
# ntdll.so needs _Unwind_Find_FDE, which the KosixOS libgcc_s lacks; RUNPATH is $ORIGIN
install -m755 "$ALPINE/usr/lib/libgcc_s.so.1" "$STAGE/usr/lib/wine/x86_64-unix/libgcc_s.so.1"
"$ROOT/ports/archiwe/servo/alpine.sh" "apk add build-base >/dev/null 2>&1; gcc -O2 -o /kosix/build/ports/wine-launcher /kosix/ports/archiwe/wine/wine.c"
install -m755 "$ROOT/build/ports/wine-launcher" "$STAGE/usr/bin/wine"
install -m755 "$ALPINE/usr/bin/wineserver" "$STAGE/usr/bin/wineserver"
for tool in wineboot winecfg wineconsole winefile winemine winepath notepad regedit msiexec; do
	ln -sf wine "$STAGE/usr/bin/$tool"
done
echo "wine: gotowe w $STAGE/usr/lib/wine"
