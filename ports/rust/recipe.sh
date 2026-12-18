VERSION=1.100.0
HOST=x86_64-unknown-linux-musl
DIST=https://static.rust-lang.org/dist
RUSTC_SHA256=82049cc477d54907c5db23d46e06e102b50255c69995aebabd0010bbc335e7dc
CARGO_SHA256=e615374f485ae55b794d1ac13cc6f8bc29b3a8bb171db2d821cb1673c3e16026
STD_SHA256=9d5211bc7b40195f9700a6f9133831832a32f50d0e2a2c0ae8af801e7656de5c
STAGE=$ROOT/build/root
RUSTLIB=$STAGE/usr/lib/rustlib/$HOST

component() {
	local name=$1 sum=$2
	unpack "$(fetch "$DIST/$name-$VERSION-$HOST.tar.xz" "$sum")" "$name-$VERSION-$HOST"
}

build_libgcc_s() {
	local unwind=$1 out=$WORK/libgcc_s
	rm -rf "$out"
	mkdir -p "$out"
	$TARGET-dynamic-gcc -O2 -fPIC -c "$PORTS/rust/libgcc_compat.c" -o "$out/libgcc_compat.o"
	$TARGET-dynamic-gcc -shared -o "$out/libgcc_s.so.1" "$out/libgcc_compat.o" \
		-Wl,-soname,libgcc_s.so.1 -Wl,--version-script="$PORTS/rust/libgcc_s.map" \
		-Wl,--whole-archive "$unwind" -Wl,--no-whole-archive
	install -Dm755 "$out/libgcc_s.so.1" "$STAGE/usr/lib/libgcc_s.so.1"
}

install_component() {
	local dir=$1
	cp -r "$dir"/. "$STAGE/usr/"
}

use_kosix_libc() {
	local dir=$RUSTLIB/lib/self-contained
	for file in crt1.o crti.o crtn.o rcrt1.o Scrt1.o libc.a; do
		install -m644 "$SYSROOT/usr/lib/$file" "$dir/$file"
	done
}

# Proc-macros are shared libraries linked with -lc -lgcc_s; rust-lld only
# searches the rustlib directory, so point it at the system libraries.
link_shared_libs() {
	printf 'INPUT(/usr/lib/libc.so)\n' > "$RUSTLIB/lib/libc.so"
	printf 'INPUT(/usr/lib/libgcc_s.so.1)\n' > "$RUSTLIB/lib/libgcc_s.so"
}

write_cargo_config() {
	install -Dm644 /dev/stdin "$STAGE/.cargo/config.toml" <<CONFIG
[target.$HOST]
linker = "/usr/lib/rustlib/$HOST/bin/rust-lld"
rustflags = ["-C", "linker-flavor=ld.lld"]

CONFIG
}

build() {
	local rustc cargo std
	rustc=$(component rustc "$RUSTC_SHA256")
	cargo=$(component cargo "$CARGO_SHA256")
	std=$(component rust-std "$STD_SHA256")
	install_component "$rustc/rustc"
	install_component "$cargo/cargo"
	install_component "$std/rust-std-$HOST"
	rm -rf "$STAGE/usr/share/doc" "$STAGE/usr/share/man" "$STAGE/usr/share/zsh" "$STAGE/usr/etc"
	build_libgcc_s "$RUSTLIB/lib/self-contained/libunwind.a"
	use_kosix_libc
	link_shared_libs
	write_cargo_config
}
