#!/usr/bin/env bash
source "$(dirname "$0")/common.sh"

order=(musl binutils gcc toolchain ncurses vim tinycc libuv lua51 lpeg luv msgpack unibilium libvterm treesitter nvim libkosix sys rust java rustpython llvm xore)

want=("$@")
[ ${#want[@]} -eq 0 ] && want=("${order[@]}")

for name in "${want[@]}"; do
	if [ ! -f "$PORTS/$name/recipe.sh" ]; then
		log "nieznany port: $name"
		exit 1
	fi
	(
		source "$PORTS/$name/recipe.sh"
		log "budowanie $name"
		build
		stamp "$name"
	)
done
log "gotowe: ${want[*]}"
