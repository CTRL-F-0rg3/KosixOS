#!/usr/bin/env bash
source "$(dirname "$0")/common.sh"

order=(musl binutils gcc toolchain ncurses vim libuv lua51 lpeg luv msgpack unibilium libvterm treesitter nvim c-tests rust llvm xore)

want=("$@")
[ ${#want[@]} -eq 0 ] && want=("${order[@]}")

for name in "${want[@]}"; do
	dir=$(port_dir "$name") || dir=
	if [ ! -f "$dir/recipe.sh" ]; then
		log "nieznany port: $name"
		exit 1
	fi
	(
		source "$dir/recipe.sh"
		log "budowanie $name"
		build
		stamp "$name"
	)
done
log "gotowe: ${want[*]}"
