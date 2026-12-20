# Xore-L

Kompilowany język programowania **xore** (LLVM). Kompilator `xore` jest w Rust (`crates/`),
a jego druga wersja — pisana w samym xore — w `selfhost/`.

| katalog | co tam jest |
|---|---|
| `docs/xore-manual.pdf` | **podręcznik języka** (źródło: `docs/manual/manual.md`, budowanie: `docs/manual/build.sh`) |
| `crates/` | kompilator w Rust: lekser, parser, loader, sema, codegen (LLVM), linker |
| `lib/` | biblioteki `core` (wszędzie) i `std` (programy dla systemu) |
| `examples/` | przykładowe programy |
| `kernel/` | jądro „Hello, world!” w xore z bootloaderem Limine (`kernel/build.sh run`) |
| `selfhost/` | kompilator xore napisany w xore — `build`/`run` jak `xore`, te same pliki bajt w bajt, kompiluje sam siebie |
| `bench/` | testy wydajności: C, Rust, Zig, Python i xore |
| `editors/` | wtyczki: vim/neovim (`editors/vim`) i VS Code/VSCodium (`editors/vscode`) |
| `install.sh`, `uninstall.sh` | instalacja kompilatora (do `PATH`), bibliotek, manuala i wtyczek |

```sh
./install.sh                 # kompilator do ~/.local/bin + wtyczki do edytorów
xore run examples/hello/main.xore
```

Bez instalacji:

```sh
cargo build --release
./target/release/xore run examples/hello/main.xore
```
