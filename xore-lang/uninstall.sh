#!/usr/bin/env bash
# Usuwa to, co zainstalował install.sh.
#
#   ./uninstall.sh                     z ~/.local
#   ./uninstall.sh --prefix /usr/local
#   ./uninstall.sh --keep-editors      bez usuwania wtyczek

set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="$HOME/.local"
REMOVE_EDITORS=1

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) PREFIX="${2:?--prefix needs a directory}"; shift ;;
        --prefix=*) PREFIX="${1#--prefix=}" ;;
        --keep-editors) REMOVE_EDITORS=0 ;;
        -h|--help) sed -n '2,7p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 1 ;;
    esac
    shift
done

step() { printf '\033[1;32m%12s\033[0m %s\n' "$1" "$2"; }

# Dowiązania usuwamy tylko, jeśli wskazują na naszą instalację.
for program in xore xore-selfhost; do
    link="$PREFIX/bin/$program"
    if [ -L "$link" ] && [ "$(readlink "$link")" = "$PREFIX/lib/xore/bin/$program" ]; then
        rm -f "$link"
        step Removed "$link"
    fi
done
if [ -d "$PREFIX/lib/xore" ]; then
    rm -rf "${PREFIX:?}/lib/xore"
    step Removed "$PREFIX/lib/xore"
fi
if [ -d "$PREFIX/share/doc/xore" ]; then
    rm -rf "${PREFIX:?}/share/doc/xore"
    step Removed "$PREFIX/share/doc/xore"
fi

# Blok PATH dopisany przez install.sh.
for rc in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do
    if [ -f "$rc" ] && grep -qF "# >>> xore >>>" "$rc"; then
        sed -i '/^# >>> xore >>>$/,/^# <<< xore <<<$/d' "$rc"
        step Updated "$rc (PATH entry removed)"
    fi
done
if [ -f "$HOME/.config/fish/conf.d/xore.fish" ]; then
    rm -f "$HOME/.config/fish/conf.d/xore.fish"
    step Removed "$HOME/.config/fish/conf.d/xore.fish"
fi

if [ "$REMOVE_EDITORS" = 1 ]; then
    "$REPO/editors/install.sh" --uninstall
fi
