# RustPython (userspace/RustPython): a Python 3 interpreter written in Rust, built
# for the own target x86_64-unknown-kosix with the "kosix" toolchain (port rust-kosix).
# Crates that pick code per OS come from build/rust-kosix/crates via the
# [patch] sections of userspace/RustPython/Cargo.toml.
STAGE=$ROOT/build/root
SOURCE=$ROOT/userspace/RustPython
LIBDIR=/usr/lib/rustpython
FEATURES=malachite-bigint,threading,stdlib,stdio,importlib,host_env,doc,ucd_3_2_0

build() {
	local target=$ROOT/build/rustpython-target
	rustup toolchain list | grep -q '^kosix' || bash "$PORTS/build.sh" rust-kosix
	(
		cd "$SOURCE"
		BUILDTIME_RUSTPYTHONPATH=$LIBDIR RUSTC_BOOTSTRAP=1 cargo +kosix build --release \
			--target x86_64-unknown-kosix -Zbuild-std=std,panic_abort \
			--no-default-features --features "$FEATURES" \
			--target-dir "$target" \
			--config "target.x86_64-unknown-kosix.linker=\"$TOOLS/bin/$TARGET-gcc\"" \
			--config 'target.x86_64-unknown-kosix.rustflags=["-Zunstable-options"]'
	)
	install -Dm755 "$target/x86_64-unknown-kosix/release/rustpython" "$STAGE/usr/bin/rustpython"
	"$TOOLS/bin/$TARGET-strip" "$STAGE/usr/bin/rustpython"
	ln -sf rustpython "$STAGE/usr/bin/python3"
	ln -sf rustpython "$STAGE/usr/bin/python"
	rm -rf "$STAGE$LIBDIR"
	mkdir -p "$STAGE$LIBDIR"
	tar -C "$SOURCE/Lib" --exclude=test --exclude=__pycache__ --exclude=idlelib --exclude=tkinter --exclude=turtledemo -cf - . | tar -C "$STAGE$LIBDIR" -xf -
}
