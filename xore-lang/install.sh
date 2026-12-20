#!/usr/bin/env bash
# Instaluje xore na Linuksie: kompilator (do PATH), biblioteki core/std, manual
# i wtyczki do edytorów (vim, nvim, VS Code, VSCodium).
#
#   ./install.sh                  wszystko, do ~/.local
#   ./install.sh --prefix /usr/local   (wtedy uruchom przez sudo)
#   ./install.sh --no-editors     bez wtyczek
#   ./install.sh --no-path        nie zmieniaj plików startowych powłoki
#   ./install.sh --selfhost       dodatkowo `xore-selfhost` (kompilator napisany w xore)
#
# Układ po instalacji (PREFIX domyślnie ~/.local):
#   PREFIX/bin/xore                   -> dowiązanie do PREFIX/lib/xore/bin/xore
#   PREFIX/lib/xore/bin/xore          kompilator
#   PREFIX/lib/xore/lib/{core,std}    biblioteki (kompilator szuka ich w <katalog programu>/../lib)
#   PREFIX/share/doc/xore/            manual PDF
# Odinstalowanie: ./uninstall.sh (z tymi samymi --prefix).

set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="$HOME/.local"
WITH_EDITORS=1
WITH_PATH=1
WITH_SELFHOST=0

usage() {
    sed -n '2,19p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) PREFIX="${2:?--prefix needs a directory}"; shift ;;
        --prefix=*) PREFIX="${1#--prefix=}" ;;
        --no-editors) WITH_EDITORS=0 ;;
        --no-path) WITH_PATH=0 ;;
        --selfhost) WITH_SELFHOST=1 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown option: $1" >&2; usage >&2; exit 1 ;;
    esac
    shift
done

step() { printf '\033[1;32m%12s\033[0m %s\n' "$1" "$2"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$1" >&2; }
has() { command -v "$1" >/dev/null 2>&1; }

# ---------- wymagania ----------

has cargo || { echo "error: cargo (Rust) is needed to build the compiler: https://rustup.rs" >&2; exit 1; }
has llvm-config || warn "llvm-config not found; the build needs LLVM (e.g. pacman -S llvm, apt install llvm-dev)"
has cc || has clang || has gcc || warn "no C compiler (cc/clang/gcc): \`xore build\` needs one to link programs"
has ld.lld || warn "ld.lld not found: needed only for --emit elf/bin (package lld)"

# ---------- kompilator ----------

step Building "xore (cargo build --release)"
cargo build --release --quiet --manifest-path "$REPO/Cargo.toml" -p xore

HOME_DIR="$PREFIX/lib/xore"
step Installing "compiler -> $HOME_DIR"
mkdir -p "$HOME_DIR/bin" "$HOME_DIR/lib" "$PREFIX/bin"
install -m 755 "$REPO/target/release/xore" "$HOME_DIR/bin/xore"
for library in core std; do
    rm -rf "${HOME_DIR:?}/lib/$library"
    cp -r "$REPO/lib/$library" "$HOME_DIR/lib/$library"
done
ln -sf "$HOME_DIR/bin/xore" "$PREFIX/bin/xore"

if [ -f "$REPO/docs/xore-manual.pdf" ]; then
    mkdir -p "$PREFIX/share/doc/xore"
    cp "$REPO/docs/xore-manual.pdf" "$PREFIX/share/doc/xore/"
    step Installing "manual -> $PREFIX/share/doc/xore/xore-manual.pdf"
fi

if [ "$WITH_SELFHOST" = 1 ]; then
    step Building "xore-selfhost (the compiler written in xore)"
    selfhost_build="$(mktemp -d)"
    "$HOME_DIR/bin/xore" build "$REPO/selfhost/main.xore" --out-dir "$selfhost_build" -o "$HOME_DIR/bin/xore-selfhost" >/dev/null
    rm -rf "$selfhost_build"
    ln -sf "$HOME_DIR/bin/xore-selfhost" "$PREFIX/bin/xore-selfhost"
fi

# ---------- PATH ----------

# Dopisuje katalog do PATH w plikach startowych powłok (blok między znacznikami,
# więc ponowna instalacja go nie powiela, a uninstall.sh umie go usunąć).
add_to_path() {
    local directory="$1" rc line
    local begin="# >>> xore >>>" end="# <<< xore <<<"
    local files=()
    [ -f "$HOME/.bashrc" ] && files+=("$HOME/.bashrc")
    [ -f "$HOME/.zshrc" ] && files+=("$HOME/.zshrc")
    [ ${#files[@]} -eq 0 ] && files+=("$HOME/.profile")
    for rc in "${files[@]}"; do
        if grep -qF "$begin" "$rc" 2>/dev/null; then
            continue
        fi
        line="export PATH=\"$directory:\$PATH\""
        printf '\n%s\n%s\n%s\n' "$begin" "$line" "$end" >> "$rc"
        step Updated "$rc (PATH += $directory)"
    done
    if [ -d "$HOME/.config/fish" ]; then
        mkdir -p "$HOME/.config/fish/conf.d"
        echo "fish_add_path -g $directory" > "$HOME/.config/fish/conf.d/xore.fish"
        step Updated "$HOME/.config/fish/conf.d/xore.fish"
    fi
}

case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *)
        if [ "$WITH_PATH" = 1 ]; then
            add_to_path "$PREFIX/bin"
            PATH_NOTE="this terminal still has the old PATH: run \`exec \$SHELL\` (or open a new terminal) to use \`xore\`"
        else
            PATH_NOTE="add $PREFIX/bin to PATH yourself"
        fi
        ;;
esac

# ---------- edytory ----------

if [ "$WITH_EDITORS" = 1 ]; then
    "$REPO/editors/install.sh"
fi

step Done "$("$HOME_DIR/bin/xore" --version 2>/dev/null || echo xore)"
if [ -n "${PATH_NOTE:-}" ]; then
    printf '\n\033[1;33mnote:\033[0m %s\n' "$PATH_NOTE"
fi
