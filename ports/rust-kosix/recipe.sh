# Rust toolchain "kosix" (rustup): the host stable compiler with a rust-src in which
# std and libc know target_os = "kosix". Programs are built with
#   cargo +kosix build -Zbuild-std --target x86_64-unknown-kosix
# Crates outside std use the rewritten crates/<name>-<version> through [patch.crates-io].
# Each line: name, version, sha256 and the rewrite script (default <name>-kosix.py).
CRATES=(
	"libc 0.2.191 65cd87c9a6d60536580b316ad985726104730a5151c99845f2490428ef91240a"
	"rustix 1.1.6 e5e76742e5294153d4dde1207dbec5bdd81eef6fabdc0d2118babadabfd858aa"
	"getrandom 0.2.17 ff2abc00be7fca6ebc474524697ae276ad847ad0a6b3faa4bcb027e9a4614ad0"
	"getrandom 0.3.4 899def5c37c4fd7b2664648c28120ecec138e4d395b459e5ca34f9cce2dd77fd"
	"getrandom 0.4.3 300e883d756b2e4ec94e02791f39b04b522276138852cfc41d9fb7e904106099"
	"cap-primitives 4.0.3 8b5f74729fd2f44701d1a8eb47e906cdb3ccd9ec0f02baad85a744b791940b18"
	"nix 0.31.4 2bc81ce8148d3b4f3274da811f11cdd824ae661ee4ef732cdb229825cf5be7f7"
	"nix 0.32.0 77730ed34f01f4990cb2ea67fec715ecebc6fab9a6396cf83c5529b13f581bdc"
	"socket2 0.6.5 c3d1e2c7f27f8d4cb10542a02c49005dbd6e93095799d6f3be745fae9f8fedd4 linux-like"
	"termios 0.3.3 411c5bf740737c7918b8b1fe232dca4dc9f8e754b8ad5e20966814001ed0ac6b linux-like"
	"libloading 0.8.9 d7c4b02199fee7c5d21a5ae7d8cfa79a6ef5bb2fc834d6e9058e89c825efdc55 linux-like"
	"libloading 0.9.0 754ca22de805bb5744484a5b151a9e1a8e837d5dc232c2d7d8c2e3492edc8b60 linux-like"
	"mac_address 1.2.2 dc044e573034e3d1f65e0fcee4467a6dc5720951cdb7ac2d16a32301ca9b4a29 linux-like"
	"errno 0.3.14 39cab71617ae0d63f51a36d69f866391735b51691dbda63cf6f96d042b63efeb linux-like"
)
# Crates that a program takes from a GitHub repository: name, owner/repo, commit,
# sha256 of the commit archive, rewrite script.
GIT_CRATES=(
	"pymath RustPython/pymath 2e5a45b9c0f75ec3da840c0c6de52c5ad64b5175 6692f2a8f33a020b081b82b95989c815a0eaba0575ca92c8389f934bfd3fb4d1 linux-like"
)
OUT=$ROOT/build/rust-kosix
SPEC=$ROOT/userspace/std/x86_64-unknown-kosix.json

host_toolchain() {
	rustup component list --toolchain stable --installed | grep -q '^rust-src' || rustup component add --toolchain stable rust-src >&2
	rustup run stable rustc --print sysroot
}

link_host_toolchain() {
	local host=$1
	rm -rf "$OUT"
	cp -al "$host" "$OUT"
	rm -rf "$OUT/lib/rustlib/src"
	mkdir -p "$OUT/lib/rustlib/src"
	cp -r "$host/lib/rustlib/src/rust" "$OUT/lib/rustlib/src/rust"
}

patch_library() {
	local library=$OUT/lib/rustlib/src/rust/library libc
	libc=$(echo "$library"/vendor/libc-0.*)
	python3 "$PORTS/rust-kosix/libc-kosix.py" "$libc"
	sed -i "/^\[patch.crates-io\]/a libc = { path = 'vendor/$(basename "$libc")' }" "$library/Cargo.toml"
	for p in "$PORTS/rust-kosix/patches"/*.patch; do
		[ -e "$p" ] || continue
		log "łatka $(basename "$p")"
		patch -d "$library" -p1 --quiet < "$p"
	done
}

install_target_spec() {
	install -Dm644 "$SPEC" "$OUT/lib/rustlib/x86_64-unknown-kosix/target.json"
}

patched_crate() {
	local name=$1 version=$2 sha256=$3 rewrite=${4:-$1} archive
	archive=$(fetch "https://static.crates.io/crates/$name/$name-$version.crate" "$sha256")
	rm -rf "$OUT/crates/$name-$version"
	mkdir -p "$OUT/crates"
	tar -C "$OUT/crates" -mxzf "$archive"
	python3 "$PORTS/rust-kosix/$rewrite-kosix.py" "$OUT/crates/$name-$version"
}

git_crate() {
	local name=$1 repo=$2 commit=$3 sha256=$4 rewrite=${5:-$1} archive dir
	archive=$(fetch "https://github.com/$repo/archive/$commit.tar.gz" "$sha256")
	dir=$OUT/crates/$name-${commit:0:12}
	rm -rf "$dir" "$OUT/crates/${repo#*/}-$commit"
	tar -C "$OUT/crates" -mxzf "$archive"
	mv "$OUT/crates/${repo#*/}-$commit" "$dir"
	python3 "$PORTS/rust-kosix/$rewrite-kosix.py" "$dir"
}

build() {
	link_host_toolchain "$(host_toolchain)"
	patch_library
	install_target_spec
	local crate
	for crate in "${CRATES[@]}"; do
		patched_crate $crate
	done
	for crate in "${GIT_CRATES[@]}"; do
		git_crate $crate
	done
	rustup toolchain link kosix "$OUT"
}
