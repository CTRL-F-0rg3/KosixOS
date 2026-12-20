#!/usr/bin/env bash
# Porównuje wynik kompilatora w xore (selfhost) z kompilatorem w Rust.
#
# Użycie: selfhost/compare.sh tokens|ast|modules|analyze|build [pliki...]
#   tokens  — tokeny z leksera (`xore tokens`)
#   ast     — drzewo składni z parsera (`xore ast`)
#   modules — moduły wczytane przez loader (`xore modules`)
#   analyze — błędy loadera i analizy (`xore build`; porównujemy tylko stderr i kod wyjścia,
#             bo stdout `xore build` to postęp budowania)
#   build   — całe budowanie (`xore build --emit exe,ll,obj`): komunikaty (bez czasu w `Finished`)
#             i każdy powstały plik bajt w bajt; pliki jak dla `modules`.
#             Opcje dla obu kompilatorów można dać w XORE_BUILD_FLAGS, np. "-O0 --emit ll".
# Bez plików `tokens` i `ast` sprawdzają wszystkie pliki .xro/.xore/.xrh w repozytorium
# (razem z plikami z błędami w selfhost/tests/errors), `modules` — wszystkie pliki
# `main.xore` (przykłady, selfhost i projekty z selfhost/tests), a `analyze` — te same pliki
# `main.xore` i programy z błędami z selfhost/tests/sema.
# Porównuje stdout, stderr (komunikaty błędów, bez kolorów) i kod wyjścia.
# Buduje oba programy, a na końcu wypisuje, ile plików dało inny wynik.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

command="${1:-}"
case "$command" in
    tokens | ast | modules | analyze | build) ;;
    *)
        echo "usage: selfhost/compare.sh tokens|ast|modules|analyze|build [files...]" >&2
        exit 2
        ;;
esac
shift

cargo build --release --quiet
(cd selfhost && ../target/release/xore build main.xore > /dev/null)

if [ $# -gt 0 ]; then
    files=("$@")
elif [ "$command" = "modules" ] || [ "$command" = "build" ]; then
    mapfile -t files < <(find . \( -path ./target -o -path '*/build' \) -prune -o \
        -name main.xore -print | sort)
elif [ "$command" = "analyze" ]; then
    # selfhost/tests/loader ma udawany plik .xrb: Rust pada dopiero przy linkowaniu, po analizie.
    mapfile -t files < <( (find . \( -path ./target -o -path '*/build' \) -prune -o \
        -name main.xore -print; ls selfhost/tests/sema/*.xore) | grep -v '^./selfhost/tests/loader/' | sort)
else
    mapfile -t files < <(find . \( -path ./target -o -path '*/build' \) -prune -o \
        \( -name '*.xro' -o -name '*.xore' -o -name '*.xrh' \) -print | sort)
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
differing=0
export NO_COLOR=1

# Uruchamia jeden kompilator; zapisuje stdout, stderr i kod wyjścia do plików `$work/$2.*`.
run() {
    local status=0
    if [ "$command" = "analyze" ] && [ "$2" = "rust" ]; then
        "$1" build "$file" --out-dir "$work/build" > "$work/$2.out" 2> "$work/$2.err" || status=$?
    elif [ "$command" = "build" ]; then
        rm -rf "$work/$2.dir"
        # shellcheck disable=SC2086 # XORE_BUILD_FLAGS to kilka opcji
        "$1" build "$file" --out-dir "$work/$2.dir" ${XORE_BUILD_FLAGS:---emit exe,ll,obj} \
            > "$work/$2.out" 2> "$work/$2.err" || status=$?
        # Inne katalogi i czas budowania to jedyne dozwolone różnice w komunikatach.
        sed -i -e "s|$work/$2.dir|OUT|g" -e 's/Finished in [0-9.]*s/Finished/' "$work/$2.out" "$work/$2.err"
    else
        "$1" "$command" "$file" > "$work/$2.out" 2> "$work/$2.err" || status=$?
    fi
    echo "$status" > "$work/$2.status"
}
parts="out err status"
if [ "$command" = "analyze" ]; then
    parts="err status"
fi

for file in "${files[@]}"; do
    run ./target/release/xore rust
    run ./selfhost/build/main xore
    different=""
    for part in $parts; do
        if ! cmp -s "$work/rust.$part" "$work/xore.$part"; then
            different="$part"
            diff "$work/rust.$part" "$work/xore.$part" | head -10 || true
            break
        fi
    done
    if [ -z "$different" ] && [ "$command" = "build" ] && [ -d "$work/rust.dir" ]; then
        if ! diff -r "$work/rust.dir" "$work/xore.dir" > /dev/null; then
            different="files"
            diff -rq "$work/rust.dir" "$work/xore.dir" | head -10 || true
        fi
    fi
    if [ -n "$different" ]; then
        differing=$((differing + 1))
        echo "different $different: $file"
    fi
done
echo "${#files[@]} file(s) checked, $differing different"
[ "$differing" -eq 0 ]
