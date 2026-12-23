#!/usr/bin/env bash
# obraz.sh out|in <build/root> <build/archiwe-root>
# Przenosi pliki z listy obraz.txt między obrazem systemu a archiwum. Niczego nie kasuje.
set -euo pipefail
shopt -s nullglob dotglob

direction=$1
root=$(realpath -m "$2")
archive=$(realpath -m "$3")
list=$(dirname "$(realpath "$0")")/obraz.txt

case $direction in
	out) from=$root to=$archive ;;
	in) from=$archive to=$root ;;
	*) echo "użycie: obraz.sh out|in <root> <archiwum>" >&2; exit 2 ;;
esac

[ -d "$from" ] || exit 0
mkdir -p "$to"
moved=0

while IFS= read -r pattern; do
	case $pattern in '' | '#'*) continue ;; esac
	for path in $(cd "$from" && eval "printf '%s\n' $pattern"); do
		[ -e "$from/$path" ] || [ -L "$from/$path" ] || continue
		if [ -d "$to/$path" ] && [ ! -L "$to/$path" ]; then
			echo "pominięto $path: katalog już jest w $to" >&2
			continue
		fi
		mkdir -p "$to/$(dirname "$path")"
		mv -f "$from/$path" "$to/$path"
		moved=$((moved + 1))
	done
done < "$list"

[ "$moved" -eq 0 ] || echo "archiwum ($direction): przeniesiono $moved pozycji"
