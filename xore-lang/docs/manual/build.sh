#!/usr/bin/env bash
# Buduje podręcznik: sprawdza przykłady (każdy program z podręcznika musi się skompilować
# i wypisać to, co pokazano) i składa PDF.
#
# Użycie: docs/manual/build.sh   → docs/xore-manual.pdf
# Potrzebne: python3 z pycairo i PyGObject (Pango), czcionki Noto Sans i DejaVu Sans Mono.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
cargo build --release --quiet
python3 docs/manual/check_examples.py docs/manual/manual.md
python3 docs/manual/render.py docs/manual/manual.md docs/xore-manual.pdf
