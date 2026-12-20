# selfhost: kompilator xore napisany w xore

Drugi kompilator, pisany równolegle z kompilatorem w Rust (`crates/`). Kompilatora w Rust
nie usuwamy. To on (stage0) buduje ten program. Służy też jako wzór: każdy etap w xore
musi dawać dokładnie te same wyniki co odpowiadający mu kod w Rust.

Selfhost jest kompletnym kompilatorem: `build` i `run` robią to samo co `xore build`
i `xore run` (program, `.elf`, `.bin`, `.ll`, `.s`, `.o`, `.xrb`, `--lib`), a wszystkie
powstałe pliki są bajt w bajt takie same jak z kompilatora w Rust. Selfhost kompiluje też
sam siebie: stage1 (zbudowany przez Rust), stage2 i stage3 to ten sam plik.

## Budowanie i uruchamianie

```sh
cargo build --release
cd selfhost && ../target/release/xore build main.xore
./build/main tokens plik.xore         # tokeny, ten sam format co `xore tokens`
./build/main ast plik.xore            # drzewo składni, ten sam format co `xore ast`
./build/main check plik.xore          # tylko lekser i parser
./build/main modules main.xore        # moduły wczytane przez loader, jak `xore modules`
./build/main analyze main.xore        # loader + sema: te same błędy co `xore build`
./build/main build app/main.xore      # cały kompilator: te same opcje co `xore build`
./build/main build k.xore --emit elf,bin --linker-script linker.ld
./build/main run app/main.xore -- a b # buduje i uruchamia, jak `xore run`
./build/main build --help             # wszystkie opcje
```

Zainstalowany przez `./install.sh --selfhost` jest dostępny jako `xore-selfhost`
(`xore-selfhost build main.xore`). Biblioteki `core`/`std` znajduje tak jak `xore`:
`$XORE_LIB`, `<katalog programu>/../lib` albo `<katalog programu>/../../lib`.

Selfhost buduje sam siebie (stage2) — wynik jest identyczny z programem z Rust:

```sh
cd selfhost
./build/main build main.xore --out-dir /tmp/stage2
cmp build/main /tmp/stage2/main       # bez różnic
```

Porównanie z kompilatorem w Rust na wszystkich plikach `.xro`/`.xore`/`.xrh` w repozytorium:

```sh
selfhost/compare.sh tokens            # lekser
selfhost/compare.sh ast               # parser
selfhost/compare.sh ast plik1.xore    # wybrane pliki
selfhost/compare.sh modules           # loader, na wszystkich `main.xore`
selfhost/compare.sh analyze           # sema: `main.xore` i programy z tests/sema
selfhost/compare.sh build             # całe budowanie: komunikaty i każdy plik bajt w bajt
XORE_BUILD_FLAGS="-O0 --emit ll" selfhost/compare.sh build   # z innymi opcjami
```

Skrypt porównuje stdout, stderr (komunikaty o błędach) i kod wyjścia. Pliki z celowymi
błędami leżą w `tests/errors/` (lekser, parser, `f"..."`, odzyskiwanie po błędach).
Projekty dla loadera: `tests/loader/` (moduły, podkatalogi, biblioteki w `lib/`, nagłówki,
`.xrb` obok nagłówka, `lib.link`) i `tests/loader_errors/` (brak modułu, biblioteki, nagłówka).
Programy z błędami analizy: `tests/sema/` (nazwy, typy, wywołania, sterowanie, własność,
elementy, `main`, moduły i nagłówki) — razem ponad 120 błędów E02xx–E04xx.
Kolory też są takie same, co można sprawdzić przez `script -qc "..." /dev/null`.

Te same testy działają w `cargo test`: `selfhost_matches_rust_front_end` (lekser, parser,
loader, sema) i `selfhost_builds_the_same_files_as_rust` (przykłady, jądro Limine, `--lib`,
błędy i kompilacja samego siebie).

## Układ

| plik                    | co robi                                          | odpowiednik w Rust              |
|-------------------------|--------------------------------------------------|---------------------------------|
| `main.xore`             | wiersz poleceń (`tokens`, `ast`, `check`, `modules`, `analyze`, `build`, `run`) | `crates/xore/src/main.rs` |
| `driver/options.xro`    | opcje `build`/`run` (`--emit`, `-o`, `--target`...) | `crates/xore/src/options.rs` |
| `driver/build.xro`      | przebieg budowania, artefakty, komunikaty        | `crates/xore/src/build.rs`      |
| `driver/header.xro`     | nagłówek `.xrh` dla `--lib`                      | `crates/xore/src/header.rs`     |
| `driver/link.xro`       | linkowanie: `cc` (program), `ld.lld` (`.elf`)    | `crates/xore_link/src/lib.rs`   |
| `driver/elf2bin.xro`    | `.elf` → `.bin` (surowy obraz pamięci)           | `xore_link/src/elf2bin.rs`      |
| `codegen/compile.xro`   | generowanie, zapis `.xrb`, łączenie modułów      | `xore_codegen/src/lib.rs`       |
| `codegen/target.xro`    | platforma docelowa, optymalizacja, zapis plików  | `xore_codegen/src/target.rs`    |
| `codegen/entry.xro`     | `main` / `_start`, funkcje czasu działania       | `xore_codegen/src/entry.rs`     |
| `codegen/gen.xro`       | stan generatora, funkcje, instrukcje, zasięgi    | `xore_codegen/src/function.rs`  |
| `codegen/expressions.xro` | wyrażenia, operatory, przypisania, `f"..."`    | `xore_codegen/src/expr.rs`      |
| `codegen/control.xro`   | `if`, `match`, pętle, `?`, `catch`, `??`         | `xore_codegen/src/control.rs`   |
| `codegen/glue.xro`      | zwalnianie, kopiowanie, porównywanie wartości    | `xore_codegen/src/glue.rs`      |
| `codegen/types.xro`     | typy xore w LLVM                                 | `xore_codegen/src/types.rs`     |
| `codegen/llvm.xro`      | cienka warstwa nad LLVM C API (`lib/llvm_c`)     | `llvm-sys`                      |
| `loader/loader.xro`     | wczytywanie modułów, bibliotek i nagłówków       | `crates/xore_loader`            |
| `sema/types.xro`        | typy (tabela, `TypeId` = indeks), nazwy typów    | `xore_sema/src/types.rs`        |
| `sema/hir.xro`          | HIR: węzły w listach (`a.hir`), funkcje, ciała   | `xore_sema/src/hir.rs`          |
| `sema/analyzer.xro`     | stan analizy, moduły, ścieżki, typy, podpowiedzi | `xore_sema/src/analyzer.rs`     |
| `sema/collect.xro`      | rejestracja, importy, sygnatury, `main`          | `xore_sema/src/collect.rs`      |
| `sema/check.xro`        | ciała funkcji, bloki, zmienne, `where`, klauzule | `xore_sema/src/check/mod.rs`    |
| `sema/expressions.xro`  | wyrażenia, operatory, `f"..."`, rzutowania       | `xore_sema/src/check/expr.rs`   |
| `sema/calls.xro`        | wywołania, metody, pola, struktury, indeksy      | `xore_sema/src/check/call.rs`   |
| `sema/control.xro`      | `if`, `match`, pętle, `?`, `catch`, przypisania  | `xore_sema/src/check/control.rs`|
| `sema/ownership.xro`    | przeniesienia, E0413–E0415                       | `xore_sema/src/ownership.rs`    |
| `text/path.xro`         | ścieżki plików (`join`, `parent`, `file_stem`...) | `std::path::Path`              |
| `diagnostics/diagnostic.xro` | błąd: kod, miejsca, notatki, podpowiedzi    | `xore_diagnostics/src/diagnostic.rs` |
| `diagnostics/codes.xro` | tytuły kodów błędów (E0001...)                   | `xore_diagnostics/src/codes.rs` |
| `diagnostics/source.xro`| plik źródłowy, linie i kolumny                   | `xore_span/src/source.rs`       |
| `diagnostics/render.xro`| wypisywanie błędu z fragmentem kodu i `^^^`      | `xore_diagnostics/src/render.rs`|
| `diagnostics/highlight.xro` | kolorowanie kodu w komunikatach              | `xore_diagnostics/src/highlight.rs` |
| `text/stderr.xro`       | pisanie na stderr                                | (`eprint!`)                     |
| `text/os_error.xro`     | opis błędu systemu (`errno`)                     | (`std::io::Error`)              |
| `lexer/token.xro`       | rodzaje tokenów, słowa kluczowe, operatory       | `xore_lexer/src/token.rs`       |
| `lexer/cursor.xro`      | czytanie tekstu znak po znaku                    | `xore_lexer/src/cursor.rs`      |
| `lexer/lexer.xro`       | główna pętla, komentarze, nazwy, operatory       | `xore_lexer/src/lexer.rs`       |
| `lexer/literals.xro`    | liczby, napisy, znaki                            | `xore_lexer/src/literals.rs`    |
| `lexer/escapes.xro`     | sekwencje ucieczki (`\n`, `\u{...}`)             | część `literals.rs`             |
| `lexer/dump.xro`        | wypisywanie tokenów dla `tokens`                 | `xore_lexer::dump`              |
| `syntax/ast.xro`        | drzewo składni (węzły w listach, numery dzieci)  | `crates/xore_ast`               |
| `syntax/printer.xro`    | wypisywanie drzewa dla `ast`                     | `xore_ast/src/print.rs`         |
| `parser/parser.xro`     | rdzeń: tokeny, błędy, odzyskiwanie, próby        | `xore_parser/src/parser.rs`     |
| `parser/items.xro`      | plik, `use`, `#included`, struktury, `impl`...   | `xore_parser/src/items.rs`      |
| `parser/functions.xro`  | funkcje: parametry, guardy, `where`, klauzule    | `xore_parser/src/functions.rs`  |
| `parser/statements.xro` | bloki i instrukcje                               | `xore_parser/src/statements.rs` |
| `parser/expressions.xro`| wyrażenia i priorytety operatorów                | `xore_parser/src/expressions.rs`|
| `parser/format.xro`     | napisy `f"..."`                                  | `xore_parser/src/format.rs`     |
| `parser/patterns.xro`   | wzorce                                           | `xore_parser/src/patterns.rs`   |
| `parser/types.xro`      | typy, ścieżki, generyki                          | `xore_parser/src/types.rs`      |
| `text/utf8.xro`         | odczyt znaków UTF-8 z `str`                      | (biblioteka Rust)               |
| `text/chars.xro`        | litery, cyfry, białe znaki                       | (biblioteka Rust)               |
| `text/position.xro`     | linia i kolumna bajtu w pliku                    | `xore_span/src/source.rs`       |
| `text/format.xro`       | liczby w kolumnach, `u128`, szesnastkowo         | (`format!`)                     |

## Czym lekser w xore różni się od leksera w Rust

- Tokeny nie przydzielają pamięci. Nazwa, napis i liczba zmiennoprzecinkowa to kawałki
  tekstu pliku. Sekwencje ucieczki w napisie rozwija dopiero `escapes::Unescaper`.
- Lekser oddaje tokeny po jednym (`lexer.next_token()`); `lexer::tokenize` zbiera je w listę
  dla parsera.
- Komunikaty o błędach są bajt w bajt takie same jak w Rust (także kolory).
- Litery i cyfry spoza ASCII są rozpoznawane przybliżonymi zakresami Unicode
  (`text/chars.xro`). Rust używa pełnych tablic Unicode.

## Czym parser w xore różni się od parsera w Rust

- Drzewo to „arena”: wszystkie wyrażenia, wzorce, typy i bloki leżą w listach obiektu `Ast`,
  a węzeł zapamiętuje numery dzieci (`ExprId`...). Nie ma `Box`, a numer kopiuje się za darmo.
- Napisy w drzewie to tekst z kodu z sekwencjami ucieczki; rozwija je dopiero `printer.xro`.
- Zamiast domknięć (`try_parse`, `lookahead`) jest `checkpoint`/`rewind` i `catch { ... }`.
- Wartość z `f"{...}"` czyta osobny lekser, a jej tokeny trafiają na chwilę na koniec listy
  tokenów parsera, więc nowe węzły lądują w tym samym drzewie.
- Błędy są zbierane w `p.errors` i wypisywane na końcu, bajt w bajt tak samo jak w Rust.

## Co dodaliśmy do stage0 (Rust) dla loadera

- `lib.link` w katalogu biblioteki: argumenty linkera (np. `-lLLVM`, `-lgtk-4`), po jednym
  w linii; `xore modules` wypisuje je jako `link ...`, `xore build` podaje je `cc`.

- `xore modules main.xore`: loader jak w `xore build` i lista modułów (ścieżka, rodzaj,
  pochodzenie, plik), `#included` i gotowych `.xrb`; błędy na stderr.
- `std::fs`: `exists`, `is_file`, `is_dir`, `canonicalize`; `std::env`: `var`.
- Gdy pliku nie da się przeczytać, oba piszą komunikat systemu
  („No such file or directory (os error 2)”).

## Co dodaliśmy do stage0 (Rust) dla parsera

- Listy `[T]` (`push`, `pop`, `len`, indeks, `for`, `.clone()`) i własność jak w Rust:
  przypisanie przenosi wartość, pamięć jest zwalniana na końcu zasięgu, a użycie po
  przeniesieniu to błąd E0413 (E0414: tego nie można przenieść, E0415: zmiana w trakcie `for`).
- `T?` z `some`/`none`, `??` i wzorcami `some(x)` / `none`.
- Napisy `f"..."` (wartości zamieniane na tekst przez `std::fmt`; `\{` i `\}` to nawiasy).
- `==` i `!=` dla enumów z danymi, struktur, list, tablic i `T?` (pole po polu).
- `xore ast` wypisuje drzewo w stałym formacie (`xore_ast::dump_module`), który da się
  powtórzyć w xore: jeden element w linii, liczby zmiennoprzecinkowe tekstem z kodu.
- Ograniczenie: napisy tworzone w czasie działania (`f"..."`, `std::fmt`) nie są jeszcze
  zwalniane.

## Co dodaliśmy do stage0 (Rust) dla leksera

- Parametry `mut` (także `mut self`) przekazują adres miejsca wywołującego: zmiennej, pola
  albo elementu tablicy. Wywołujący musi mieć zmienną `mut`, a ta sama zmienna nie może
  trafić drugi raz do tego samego wywołania (błąd E0412). Parametr `own` jest na razie
  kopią, którą funkcja może zmieniać. Pełna własność przyjdzie z `[T]`.
- `std::env`: `arg_count()` i `arg(i)`.
- `std::fs`: `read_file(path) -> str ! str`.
- `xore tokens` wypisuje tokeny w stałym formacie (`xore_lexer::dump`), który da się powtórzyć
  w xore. Liczby zmiennoprzecinkowe są wypisywane tekstem z kodu, a napisy mają ustalone
  zasady ucieczki.

## Plan

1. **Lekser** — gotowe.
2. **Parser** — gotowe (to samo drzewo co `xore ast` na wszystkich plikach w repozytorium).
3. **Komunikaty o błędach** — gotowe (to samo stderr co Rust dla `tokens`/`ast`/`check`).
4. **Loader** — gotowe (to samo `xore modules`, także błędy E0200–E0202).
5. **Sema** — gotowe (te same błędy co `xore build`; 120/120 losowo zepsutych wersji
   selfhosta daje identyczne stderr).
6. **Generator kodu** — gotowe. LLVM C API wołane przez `extern fn`, wskaźniki LLVM
   (`LLVMModuleRef`...) jako `usize`. Ta sama kolejność wywołań LLVM co w Rust, więc
   IR jest identyczny (także nazwy bloków i zmiennych).
7. **Sterownik** (`build`, `run`, linkowanie, `.bin`, `--lib`) — gotowe.
8. **stage1 → stage2 → stage3** — gotowe: wszystkie trzy to ten sam plik.

## Jak selfhost obchodzi braki języka

- Nie ma odczytu komunikatu błędu z `T ! E` (`catch` bez nazwy), więc funkcje, których
  błąd trzeba pokazać, zwracają `T?` i zapisują opis w parametrze `mut error : str`,
  albo zwracają `str?` (`none` — udało się).
- Nie ma wskaźników: bajty spod adresu z C (`timespec`, `errno`) czytamy jako napisy
  (`xore_pointer_text(adres + i)`; pusty napis to bajt zero). Pliki binarne (`.elf`) czytamy
  bajt po bajcie (`fgetc`) do `[u8]`, bo `str` nie może zawierać bajtu zero.
