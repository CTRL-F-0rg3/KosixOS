title: Podręcznik języka
subtitle: Jak pisać programy w xore — od pierwszego programu po jądro systemu
short: podręcznik języka
version: xore 0.1.0 · LLVM 23 · grudzień 2026
author: xore
sample: fn main() -> unit {\n    let name : str = "xore";\n    print(f"Hello, {name}!");\n}

# Wprowadzenie

**xore** (czyt. *ksor*, od „x + core”) to kompilowany język programowania oparty na wyrażeniach.
Programy w xore są tłumaczone przez LLVM na kod maszynowy: zwykłe programy dla systemu
operacyjnego, statyczne pliki `.elf` bez systemu albo surowe obrazy `.bin` — na przykład
jądro systemu uruchamiane przez bootloader.

Najważniejsze cechy języka:

- **jawne typy** — każda zmienna, parametr i wynik funkcji ma zapisany typ,
- **wszystko jest wyrażeniem** — `if`, `match` i bloki mają wartość,
- **błędy jako wartości** — funkcja `-> T ! E` zwraca wynik albo błąd; `?`, `catch`, `fail`,
- **własność jak w Rust** — listy mają jednego właściciela, kompilator pilnuje przeniesień,
- **kontrakty** — warunki `requires`/`ensures`, guardy i wiązania `where` w nagłówku funkcji,
- **moduły i biblioteki** — `use crate::...` dla kodu projektu, `use import ...` dla bibliotek,
- **współpraca z C** — `extern fn` i biblioteki z nagłówkiem `.xrh` oraz kodem `.xrb`.

Podręcznik opisuje język w wersji 0.1.0, tak jak działa w obecnym kompilatorze. Części składni,
które kompilator już rozpoznaje, ale jeszcze nie tłumaczy (np. generyki), zebrano w rozdziale
„Czego jeszcze nie ma”.

## Pliki xore

| rozszerzenie | co zawiera |
|---|---|
| `.xore` | plik główny programu (`main.xore`) |
| `.xro` | moduł z kodem (np. `models.xro`) |
| `.xrh` | nagłówek: same deklaracje funkcji i typów (jak `.h` w C) |
| `.xrb` | skompilowany moduł — bitcode LLVM (jak `.o`/`.a`) |
| `lib.link` | argumenty linkera biblioteki, np. `-lgtk-4` (rozdział o bibliotekach) |

## Pierwszy program

```xore-run
fn main() -> unit {
    print("Hello, world!");
}
```

```output
Hello, world!
```

Zapisz go jako `hello/main.xore` i zbuduj:

```sh
$ xore build hello/main.xore      # program: hello/build/main
$ ./hello/build/main
Hello, world!
$ xore run hello/main.xore        # zbuduj i od razu uruchom
```

Każdy program zaczyna się od funkcji `main`. Może ona zwracać `unit` (nic), `i32` (kod
wyjścia programu) albo mieć typ błędu, np. `-> unit ! str` — wtedy błąd zwrócony z `main`
zostanie wypisany, a program zakończy się kodem 1.

# Kompilator xore

## Instalacja

Na Linuksie wystarczy jeden skrypt z katalogu głównego repozytorium (potrzebne są: Rust/`cargo`,
LLVM, kompilator C do linkowania programów, a dla `.elf`/`.bin` — `ld.lld`):

```sh
./install.sh
```

Skrypt buduje kompilator i instaluje go w `~/.local`:

| ścieżka | co to jest |
|---|---|
| `~/.local/bin/xore` | polecenie `xore` (dowiązanie) |
| `~/.local/lib/xore/bin/xore` | sam kompilator |
| `~/.local/lib/xore/lib/` | biblioteki `core` i `std` |
| `~/.local/share/doc/xore/` | ten podręcznik |

Jeśli `~/.local/bin` nie ma w `PATH`, skrypt dopisuje go do `~/.bashrc` i `~/.zshrc`
(w bloku `# >>> xore >>>`). Terminal otwarty przed instalacją ma jeszcze stary `PATH` —
wystarczy w nim wpisać `exec $SHELL` albo otworzyć nowy. Instaluje też wtyczki
do edytorów, które znajdzie w systemie (patrz niżej).

| opcja | znaczenie |
|---|---|
| `--prefix /usr/local` | inny katalog instalacji (wtedy przez `sudo`) |
| `--no-editors` | bez wtyczek do edytorów |
| `--no-path` | bez zmian w plikach startowych powłoki |
| `--selfhost` | także `xore-selfhost` — kompilator napisany w xore |

Odinstalowanie: `./uninstall.sh` (z tym samym `--prefix`). Biblioteki można też wskazać
zmienną `XORE_LIB`, a kompilator C i linker — zmiennymi `XORE_CC` i `XORE_LD`.

## Edytory

Wtyczki są w katalogu `editors/`; `editors/install.sh` instaluje je osobno
(`--link` — dowiązania do repozytorium, `--uninstall` — usunięcie).

| edytor | gdzie trafia wtyczka | co daje |
|---|---|---|
| vim, neovim | `~/.vim/pack/xore/start/xore`, `~/.local/share/nvim/site/pack/xore/start/xore` | kolory składni, wcięcia, komentarze, `:make` |
| LazyVim (lazy.nvim) | dodatkowo `~/.config/nvim/lua/plugins/xore.lua` | to samo + ikona plików w mini.icons |
| VS Code, VSCodium | rozszerzenie `xore-lang.xore` (plik `.vsix`) | kolory składni, ikona plików, nawiasy, komentarze, `$xore` |

Pliki `.xore`, `.xro` i `.xrh` rozpoznawane są automatycznie. Podświetlane są słowa kluczowe,
typy, stałe, liczby, napisy razem z sekwencjami ucieczki, wartości `{...}` w `f"..."`
(jako zwykły kod), dyrektywy `#included` i komentarze (także zagnieżdżone `/* */`).

lazy.nvim nie ładuje zwykłych pakietów vima, dlatego przy LazyVim skrypt dopisuje xore do
listy wtyczek (plik `lua/plugins/xore.lua`, usuwany przez `--uninstall`).

Ikona plików xore w VS Code działa z domyślnym motywem ikon (Seti) i z każdym motywem, który
nie ma własnej ikony dla xore.

W vim/neovim `:make` uruchamia `xore build` dla bieżącego pliku, a błędy trafiają na listę
quickfix (`:copen`, `:cnext`). W VS Code dopasowanie błędów `$xore` podpina się do zadania
w `.vscode/tasks.json`:

```text
{
  "version": "2.0.0",
  "tasks": [{
    "label": "xore build",
    "type": "shell",
    "command": "xore build ${file}",
    "group": { "kind": "build", "isDefault": true },
    "problemMatcher": "$xore"
  }]
}
```

Wtedy `Ctrl+Shift+B` buduje program, a błędy pojawiają się w kodzie i w panelu „Problems”.

## Polecenia

| polecenie | co robi |
|---|---|
| `xore build main.xore` | buduje program (domyślnie plik wykonywalny w `build/` obok pliku) |
| `xore run main.xore -- argumenty` | buduje i uruchamia; argumenty po `--` trafiają do programu |
| `xore check pliki...` | sprawdza składnię plików (bez budowania) |
| `xore explain E0300` | wyjaśnia kod błędu: przyczyna, przykład, jak naprawić |
| `xore tokens pliki...` | wypisuje tokeny (dla narzędzi i nauki) |
| `xore ast pliki...` | wypisuje drzewo składni |
| `xore modules main.xore` | wypisuje moduły i biblioteki, które program wczytuje |
| `xore --version` | wersja kompilatora i LLVM |

## Opcje budowania

| opcja | znaczenie |
|---|---|
| `--emit exe,elf,bin,xrb,ll,asm,obj` | co ma powstać (można kilka, po przecinku) |
| `-o ścieżka` | gdzie zapisać plik wykonywalny |
| `--out-dir katalog` | katalog na wyniki (domyślnie `build/` obok pliku głównego) |
| `--target triple` | platforma docelowa, np. `aarch64-unknown-linux-gnu` |
| `--name nazwa` | nazwa programu (domyślnie nazwa pliku głównego) |
| `--lib` | buduje bibliotekę: `build/nazwa/lib.xrb` + `lib.xrh` |
| `--linker-script plik` | skrypt linkera dla `elf`/`bin` (np. jądro w górnej połowie pamięci) |
| `-O0` … `-O3` | poziom optymalizacji (domyślnie `-O2`) |
| `-v`, `--verbose` | pokazuje polecenia linkera |

Rodzaje wyników `--emit`:

- `exe` — zwykły program dla systemu (z biblioteką `std`),
- `elf` — statyczny ELF bez systemu operacyjnego (tylko `core`),
- `bin` — surowy obraz pamięci zrobiony z `.elf` (np. dla bootloadera albo mikrokontrolera),
- `xrb`, `ll`, `asm`, `obj` — pliki pośrednie: bitcode, tekst LLVM IR, asembler, plik obiektowy.

## Kompilator napisany w xore

W katalogu `selfhost/` jest drugi kompilator, napisany w samym xore. Ma te same polecenia
`build` i `run`, te same opcje i daje te same pliki (bajt w bajt) co `xore`. Kompiluje
też sam siebie.

```text
./install.sh --selfhost                     # instaluje go jako xore-selfhost
xore-selfhost build main.xore               # jak xore build
xore-selfhost run main.xore -- argumenty    # jak xore run
xore-selfhost build main.xore --emit elf,bin --linker-script linker.ld
```

Bez instalacji: `cd selfhost && xore build main.xore`, a potem `selfhost/build/main build ...`.
Kompilator w Rust zostaje — buduje pierwszą wersję selfhosta i służy do porównań
(`selfhost/compare.sh build`).

## Jak wyglądają błędy

Kompilator pokazuje błąd razem z fragmentem kodu, wskazuje miejsce (`^^^`) i podpowiada,
jak go naprawić. Każdy błąd ma kod, który można rozwinąć poleceniem `xore explain`.

```text
error[E0300]: mismatched types
--> main.xore:2:19
    |
  1> fn main() -> unit {
  2>     let x : i32 = "text";
    |                   ^^^^^^ expected `i32`, found `str`
  3> }
    |
= note: text is never converted to a number implicitly
= docs: run xore explain E0300 for a detailed explanation

error: could not compile `main` due to 1 previous error
```

Na terminalu komunikaty są kolorowe; zmienna środowiskowa `NO_COLOR=1` wyłącza kolory.

# Podstawy

## Komentarze

```xore
// komentarz do końca linii
/* komentarz
   blokowy */
```

## Zmienne i stałe

Zmienne tworzy `let`. Typ zapisuje się po dwukropku i jest **zawsze wymagany**. Zmienne są
domyślnie niezmienne; zmienną, której wartość będzie się zmieniać, oznacza się `mut`.

```xore
let name : str = "xore";
let mut counter : u64 = 0;
counter += 1;

const MAX_SIZE : usize = 1024;     // stała, liczona przy kompilacji
```

Stałe (`const`) zapisuje się poza funkcjami, wielkimi literami. Mogą być publiczne
(`public const`) i używane z innych modułów.

## Typy podstawowe

| typ | co to jest | przykład |
|---|---|---|
| `i8` `i16` `i32` `i64` `i128` `isize` | liczby całkowite ze znakiem | `-42` |
| `u8` `u16` `u32` `u64` `u128` `usize` | liczby całkowite bez znaku | `255` |
| `f32` `f64` | liczby zmiennoprzecinkowe | `3.14`, `1.5e3` |
| `bool` | prawda / fałsz | `true`, `false` |
| `char` | znak Unicode | `'x'`, `'ż'`, `'\n'` |
| `str` | napis UTF-8 (niezmienny) | `"xore"` |
| `unit` | „nic” — wynik funkcji bez wartości | `()` |

Zapisy liczb: `0xFF` (szesnastkowo), `0b1010` (dwójkowo), `0o17` (ósemkowo), `1_000_000`
(podkreślenia dla czytelności), `1.5e3` (wykładnik). Literał poza zakresem typu jest błędem
kompilacji (E0305), np. `let b : u8 = 300;`.

## Konwersje

Typy nigdy nie zmieniają się same. Konwersję zapisuje się jawnie przez `as`:

```xore-run
fn main() -> unit {
    let x : i32 = 65;
    print(x as f64 / 2.0);
    print(x as u8 as char);
    print(300.7 as u8);      // f64 -> u8: z nasyceniem
    print(-1 as u8);         // i32 -> u8: obcięcie bitów
}
```

```output
32.5
A
255
255
```

## Operatory

| grupa | operatory |
|---|---|
| arytmetyka | `+` `-` `*` `/` `%` `**` (potęga) |
| porównania | `==` `!=` `<` `<=` `>` `>=` |
| logika | `and` `or` `not` |
| bity | `&` `\|` `^` `~` `<<` `>>` |
| przypisanie | `=` `+=` `-=` `*=` `/=` `%=` i pozostałe |
| przepływ | `\|>` (pipe), `??` (wartość domyślna), `?` (przekazanie błędu) |

Dzielenie liczb całkowitych obcina w stronę zera, a `%` ma znak dzielnej. Dzielenie przez zero
i przepełnienie indeksu kończą program komunikatem `panic`. Operator `|>` wstawia wartość jako
pierwszy argument funkcji: `10 |> clamp(0, 5)` to `clamp(10, 0, 5)`.

```xore-run
fn twice(n : i32) -> i32 = n * 2;

fn main() -> unit {
    print(2 ** 10);
    print(-17 / 5);
    print(-17 % 5);
    print(0b1100 & 0b1010 | 1 << 4);
    print(not true or 3 > 2 and true);
    print(21 |> twice());
}
```

```output
1024
-3
-2
24
true
42
```

## Wypisywanie

Wbudowana funkcja `print(x)` wypisuje wartość dowolnego typu podstawowego i przechodzi do nowej
linii. Liczby zmiennoprzecinkowe zawsze mają część ułamkową (`2.0`, nie `2`). Bez nowej linii
piszą funkcje `std::io::write_str`, `write_int`, `write_float` i podobne.

# Napisy

Napis `str` to ciąg bajtów UTF-8 razem z długością. Napisy są niezmienne.

```xore-run
fn main() -> unit {
    let text : str = "Hello, xore";
    print(text.len());        // długość w bajtach
    print(text[0]);           // bajt (u8)
    print(text[7..11]);       // wycinek: bajty od 7 do 10
    print(text == "Hello, xore");
}
```

```output
11
72
xore
true
```

## Sekwencje ucieczki

| zapis | znaczenie |
|---|---|
| `\n` `\t` `\r` | nowa linia, tabulator, powrót karetki |
| `\\` `\"` `\'` | ukośnik, cudzysłów, apostrof |
| `\0` | bajt zero |
| `\x41` | bajt o kodzie szesnastkowym |
| `\u{1F600}` | znak Unicode o podanym kodzie |

## Napisy formatowane `f"..."`

Napis z prefiksem `f` może zawierać wyrażenia w klamrach — ich wartości są wstawiane jako tekst.
Klamrę jako zwykły znak zapisuje się `\{` i `\}`.

```xore-run
fn main() -> unit {
    let name : str = "Ala";
    let age : i32 = 30;
    print(f"{name} ma {age} lat, za rok {age + 1}.");
    print(f"{1.5 * 2.0} {true} {'x'} \{dosłownie\}");
}
```

```output
Ala ma 30 lat, za rok 31.
3.0 true x {dosłownie}
```

Napisy `f"..."` korzystają z modułu `std::fmt`, więc działają w programach dla systemu (`exe`),
ale nie w plikach `.elf`/`.bin` bez systemu.

# Sterowanie przepływem

W xore prawie wszystko jest wyrażeniem. Ostatnie wyrażenie bloku **bez średnika** jest jego
wartością:

```xore
let area : f64 = {
    let side : f64 = 4.0;
    side * side            // wartość bloku
};
```

## if, elif, else

```xore
let label : str = if x > 100 { "duże" }
    elif x > 10 { "średnie" }
    else { "małe" };
```

Warunek musi być typu `bool` (liczba nie jest warunkiem). Gdy `if` jest wartością, wszystkie
gałęzie muszą mieć ten sam typ, a `else` jest wymagane.

## match

`match` porównuje wartość z kolejnymi wzorcami i wybiera pierwszą pasującą gałąź.

```xore-run
fn classify(n : i32) -> str = match n {
    0 => "zero",
    1 | 2 | 3 => "mała",
    4..=9 => "cyfra",
    x if x < 0 => "ujemna",
    _ => "duża",
};

fn main() -> unit {
    print(classify(0));
    print(classify(7));
    print(classify(-4));
    print(classify(100));
}
```

```output
zero
cyfra
ujemna
duża
```

Wzorce: literały (`0`, `'a'`, `"tekst"`, `true`), zakresy (`1..=9`, `'a'..='z'`), alternatywy
`|`, nazwa wiążąca wartość (`x`), `_` (cokolwiek), warianty enumów (`Shape::Circle(r)`),
`some(v)` i `none`. Po wzorcu może stać warunek `if`. Kompilator sprawdza, że `match` obejmuje
wszystkie przypadki (błąd E0404).

## Pętle

```xore-run
fn main() -> unit {
    let mut sum : i32 = 0;
    for i in 0..10 {            // 0, 1, ..., 9
        if i == 3 { continue; }
        if i == 8 { break; }
        sum += i;
    }
    print(sum);

    for i in 1..=3 {            // 1, 2, 3
        std::io::write_int(i as i64);
    }
    print("");

    let primes : [i32; 4] = [2, 3, 5, 7];
    for p in primes {
        std::io::write_int(p as i64);
        std::io::write_str(" ");
    }
    print("");

    let mut n : u64 = 27;
    let mut steps : i32 = 0;
    while n != 1 {
        n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 };
        steps += 1;
    }
    print(steps);
}
```

```output
25
123
2 3 5 7 
111
```

`for` przechodzi po zakresie (`a..b` bez końca, `a..=b` z końcem), po tablicy albo po liście.
`while` powtarza, dopóki warunek jest prawdziwy. `break` kończy pętlę, `continue` przechodzi do
następnego obrotu, `return` kończy funkcję.

# Funkcje

```xore
fn add(a : i32, b : i32) -> i32 {
    a + b
}

fn square(n : i32) -> i32 = n * n;     // funkcja jednowyrażeniowa
```

Wynik funkcji to wartość jej bloku albo `return wartość;`. Funkcja bez wyniku ma typ `unit`.

## Parametry domyślne i nazwane

```xore-run
fn greet(name : str, greeting : str = "Hello") -> unit {
    print(f"{greeting}, {name}!");
}

fn main() -> unit {
    greet("Ala");
    greet("Ola", greeting: "Cześć");
}
```

```output
Hello, Ala!
Cześć, Ola!
```

Parametr z wartością domyślną można pominąć. Argumenty można podawać po nazwie (`nazwa: wartość`),
po argumentach pozycyjnych.

## Tryby parametrów: zwykły, mut, own

| zapis | co dostaje funkcja |
|---|---|
| `x : T` | wartość do odczytu (pożyczoną) — domyślnie |
| `mut x : T` | miejsce wywołującego: zmiany są widoczne u niego |
| `own x : T` | wartość na własność: wywołujący ją oddaje (rozdział o własności) |

```xore-run
fn bump(mut counter : i32, by : i32) -> unit {
    counter += by;
}

fn swap(mut a : i32, mut b : i32) -> unit {
    let t : i32 = a;
    a = b;
    b = t;
}

fn main() -> unit {
    let mut n : i32 = 1;
    bump(n, 10);
    print(n);
    let mut x : i32 = 5;
    let mut y : i32 = 7;
    swap(x, y);
    print(f"{x} {y}");
}
```

```output
11
7 5
```

Argument dla parametru `mut` musi być zmienną `mut` (albo jej polem czy elementem) i nie może
być tym samym miejscem co inny argument (E0412).

## Modyfikatory funkcji

| zapis | znaczenie |
|---|---|
| `public fn` | widoczna w innych modułach (domyślnie funkcja jest prywatna) |
| `pure fn` | bez efektów ubocznych: może wołać tylko inne funkcje `pure` (E0406) |
| `inline fn` | zawsze wstawiana w miejsce wywołania |
| `const fn` | funkcja stałej |
| `extern fn` | funkcja z biblioteki C (deklaracja bez ciała) |

Modyfikatory można łączyć: `public pure fn`.

## Guardy

Między listą parametrów a typem wyniku można zapisać **guardy** — warunki sprawdzane przed
ciałem funkcji, które wychodzą z niej wcześniej:

```xore
fn clamp(v : i32, lo : i32, hi : i32)
    if (v < lo) { return lo; }
    else if (v > hi) { return hi; }
    -> i32
{
    v
}
```

## where: wartości pomocnicze

`where nazwa : Typ = wartość` liczy wartość przed ciałem; kolejne `where` widzą poprzednie.
Wariant `where ... else { ... }` działa dla funkcji z błędem: gdy wartości nie ma (błąd),
wykonuje się blok `else`, który musi wyjść z funkcji (E0405).

```xore-run
fn parse_digit(c : char) -> u8 ! str {
    if c < '0' or c > '9' { fail "not a digit"; }
    (c as u8) - 48
}

fn digit_or_zero(c : char)
    where d : u8 = parse_digit(c) else { return 0; }
    where twice : u8 = d * 2
    -> u8
{
    twice
}

fn main() -> unit {
    print(digit_or_zero('7'));
    print(digit_or_zero('x'));
}
```

```output
14
0
```

## Kontrakty: requires i ensures

`requires (warunek)` sprawdza argumenty przy wejściu, `ensures (|wynik| warunek)` — wynik przy
wyjściu. Niespełniony kontrakt kończy program komunikatem `panic`.

```xore
fn isqrt(n : i64)
    requires (n >= 0)
    ensures  (|r| r * r <= n and (r + 1) * (r + 1) > n)
    -> i64
{
    let mut r : i64 = 0;
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}
```

Kolejność części nagłówka jest stała:
`fn nazwa(parametry) [guardy] [requires/ensures] [where ...] -> Typ { ciało }`.

## Funkcje wieloklauzulowe

Funkcję można zapisać jako listę klauzul — wzorców dla argumentów, sprawdzanych po kolei:

```xore-run
fn fib
    | (0) -> u64 = 0;
    | (1) -> u64 = 1;
    | (n : u64) -> u64 = fib(n - 1) + fib(n - 2);

fn main() -> unit {
    print(fib(30));
}
```

```output
832040
```

# Tablice i listy

## Tablice o stałym rozmiarze

`[T; N]` to dokładnie `N` wartości typu `T`. Rozmiar jest częścią typu.

```xore
let numbers : [i32; 5] = [1, 2, 3, 4, 5];
let zeros : [u8; 64] = [0; 64];                    // 64 razy 0
let grid : [[i32; 3]; 2] = [[0; 3]; 2];            // tablica tablic
let first : i32 = numbers[0];
let count : usize = numbers.len();
grid[1][2] = 42;                                    // zmienna musi być `mut`
```

Indeks spoza tablicy kończy program komunikatem `panic` (sprawdzane w czasie działania).

## Listy

`[T]` to lista o zmiennej długości (elementy leżą na stercie).

```xore-run
fn main() -> unit {
    let mut names : [str] = ["Ala", "Ola"];
    names.push("Ela");
    print(names.len());
    print(names[2]);
    match names.pop() {
        some(last) => print(f"zdjęto {last}"),
        none => print("lista była pusta"),
    }
    for name in names {
        print(name);
    }
}
```

```output
3
Ela
zdjęto Ela
Ala
Ola
```

| metoda | wynik |
|---|---|
| `list.len()` | liczba elementów (`usize`) |
| `list.push(x)` | dopisuje element na końcu (lista musi być `mut`) |
| `list.pop()` | zdejmuje ostatni element: `T?` (`none`, gdy pusta) |
| `list.clone()` | niezależna kopia listy |

Listy mają **właściciela** — przypisanie listy do innej zmiennej ją przenosi (rozdział
„Własność”).

# Struktury i enumy

## Struktury

```xore-run
struct Point {
    x : f64,
    y : f64,
}

impl Point {
    public fn new(x : f64, y : f64) -> Self = Self { x, y };

    public fn length_squared(self) -> f64 = self.x * self.x + self.y * self.y;

    public fn move_by(mut self, dx : f64, dy : f64) -> unit {
        self.x += dx;
        self.y += dy;
    }
}

fn main() -> unit {
    let mut p : Point = Point::new(3.0, 4.0);
    print(p.length_squared());
    p.move_by(1.0, 0.0);
    print(p.x);
    let q : Point = Point { y: 0.0, ..p };      // kopia z jedną zmianą
    print(q.x);
}
```

```output
25.0
4.0
4.0
```

- `Point { x: 1.0, y: 2.0 }` tworzy wartość; `Point { x, y }` to skrót dla zmiennych o tych nazwach,
- `..p` uzupełnia pozostałe pola wartościami z `p`,
- metody zapisuje się w `impl`; `self` to wartość, na której wołamy metodę (`mut self` może ją zmienić),
- `Self` w `impl` oznacza typ, dla którego piszemy metody,
- funkcja w `impl` bez `self` (np. `new`) jest wołana przez `Point::new(...)`.

Pola są widoczne w innych modułach tylko jako `public x : f64`.

## Enumy

Enum to wybór jednej z kilku form; każda może nieść dane.

```xore-run
enum Shape {
    Circle(f64),
    Rect(f64, f64),
    Empty,
}

fn area(shape : Shape) -> f64 = match shape {
    Shape::Circle(r) => 3.14159 * r * r,
    Shape::Rect(w, h) => w * h,
    Shape::Empty => 0.0,
};

fn main() -> unit {
    print(area(Shape::Rect(2.0, 3.0)));
    print(area(Shape::Circle(1.0)));
    print(Shape::Empty == Shape::Empty);
}
```

```output
6.0
3.14159
true
```

Enumy, struktury i listy można porównywać `==` (porównanie wszystkich pól). Enum może zawierać
listę samego siebie, np. drzewo: `enum Tree { Leaf(i32), Node([Tree]) }`.

## Aliasy typów

```xore
type Id = u64;              // Id to inna nazwa dla u64
```

# Wartości opcjonalne

`T?` to wartość typu `T` albo jej brak: `some(wartość)` lub `none`.

```xore-run
fn find(items : [i32], wanted : i32) -> usize? {
    for i in 0..items.len() {
        if items[i] == wanted { return some(i); }
    }
    none
}

fn main() -> unit {
    let items : [i32] = [4, 8, 15, 16];
    print(find(items, 15) ?? 999);
    print(find(items, 42) ?? 999);
    match find(items, 16) {
        some(index) => print(f"jest pod indeksem {index}"),
        none => print("nie ma"),
    }
}
```

```output
2
999
jest pod indeksem 3
```

`a ?? b` daje wartość z `a` albo — gdy jej nie ma — `b`. Po `??` może też stać `return`
albo blok, który wychodzi z funkcji: `let x : i32 = maybe ?? return;`.

# Obsługa błędów

Funkcja, która może się nie udać, ma w typie wyniku `! TypBłędu`. Zwraca albo wartość,
albo błąd — nie ma wyjątków.

```xore-run
fn divide(a : f64, b : f64) -> f64 ! str {
    if b == 0.0 { fail "dzielenie przez zero"; }
    a / b
}

fn average(sum : f64, count : f64) -> f64 ! str {
    let result : f64 = divide(sum, count)?;      // błąd idzie dalej
    result
}

fn main() -> unit {
    print(divide(9.0, 2.0) catch 0.0);
    print(average(1.0, 0.0) catch -1.0);
    let safe : f64 = divide(1.0, 0.0) catch {
        print("nie wolno dzielić przez zero");
        0.0
    };
    print(safe);
}
```

```output
4.5
-1.0
nie wolno dzielić przez zero
0.0
```

| zapis | znaczenie |
|---|---|
| `fail błąd;` | kończy funkcję z błędem |
| `wywołanie?` | przy błędzie kończy bieżącą funkcję z tym samym błędem |
| `wywołanie catch wartość` | przy błędzie używa wartości zastępczej (albo bloku) |
| `where x : T = wywołanie else { ... }` | przy błędzie wykonuje blok, który wychodzi z funkcji |

Wyniku funkcji z błędem nie można użyć bez obsługi błędu (E0310). `?` i `fail` działają tylko
w funkcjach, które same mogą zwrócić błąd tego typu (E0311).

## Błąd z main

```xore
use import std::fs;

fn main() -> unit ! str {
    let text : str = fs::read_file("config.txt")?;
    print(text.len());
}
```

Jeśli pliku nie ma, program wypisze `error: cannot open the file` i zakończy się kodem 1.

# Własność

Listy (i wartości zawierające listy) mają dokładnie jednego **właściciela**. Kiedy właściciel
znika (koniec bloku), pamięć jest zwalniana — bez odśmiecacza i bez ręcznego `free`.

## Przeniesienie

Przypisanie listy do innej zmiennej, zwrócenie jej z funkcji, przekazanie do parametru `own`,
wstawienie do struktury albo `push` — **przenosi** wartość. Starej zmiennej nie wolno już używać:

```xore
let first : [i64] = [1, 2, 3];
let second : [i64] = first;        // lista przechodzi do `second`
print(first.len());                // błąd E0413: `first` została przeniesiona
```

Potrzebna jest kopia? `first.clone()`. Zmienna znów jest użyteczna, gdy dostanie nową wartość
(`first = [4, 5];`).

## Pożyczanie

Zwykły parametr **pożycza** wartość: funkcja może ją czytać, ale wywołujący nadal jest jej
właścicielem. Tak samo `len()`, indeks `a[i]`, `for x in a` i `match a`.

```xore-run
struct Bag { items : [i64] }

fn total(bag : Bag) -> i64 {             // pożycza
    let mut sum : i64 = 0;
    for item in bag.items { sum += item; }
    sum
}

fn consume(own bag : Bag) -> usize = bag.items.len();   // przejmuje

fn main() -> unit {
    let bag : Bag = Bag { items: [1, 2, 3] };
    print(total(bag));        // bag dalej należy do main
    print(total(bag));
    print(consume(bag));      // teraz bag należy do consume
}
```

```output
6
6
3
```

## Czego nie wolno

| błąd | sytuacja | rozwiązanie |
|---|---|---|
| E0413 | użycie po przeniesieniu (także w poprzednim obrocie pętli) | `.clone()` albo nowa wartość |
| E0414 | przeniesienie pola, elementu listy albo parametru pożyczonego | `.clone()`, parametr `own` |
| E0415 | zmiana listy, po której idzie `for` albo której części trzyma `match` | najpierw skończyć pętlę |

Kompilator śledzi przeniesienia także przez gałęzie `if`/`match` i pętle: lista przeniesiona
w jednej gałęzi jest potem „może przeniesiona” i też nie wolno jej użyć.

# Moduły i biblioteki

## Moduły projektu

Każdy plik `.xro` obok `main.xore` jest modułem. Ścieżki zaczynają się od `crate`:

| w kodzie | plik |
|---|---|
| `use crate::models::User;` | `models.xro` (albo `models.xore`, `models.xrh`) |
| `use crate::utils::math;` | `utils/math.xro` |
| `use crate::utils::{math, text};` | kilka modułów naraz |
| `use crate::config as cfg;` | moduł pod inną nazwą |

Wszystko jest domyślnie prywatne. Inne moduły widzą tylko to, co oznaczono `public` (E0205).

```xore
// geometry.xro
public struct Circle { public radius : f64 }

public fn area(c : Circle) -> f64 = 3.14159 * c.radius * c.radius;

// main.xore
use crate::geometry;
use crate::geometry::Circle;

fn main() -> unit {
    print(geometry::area(Circle { radius: 2.0 }));
}
```

## Biblioteki

Biblioteki wczytuje `use import`. Kompilator szuka ich najpierw w katalogu `lib/` obok
`main.xore`, potem w bibliotekach dostarczonych z xore (`core`, `std`; katalog można wskazać
zmienną `XORE_LIB`).

| w kodzie | plik |
|---|---|
| `use import std::io;` | `<biblioteki>/std/io.xro` |
| `use import json;` | `lib/json/lib.xro` (albo `lib.xrh` + `lib.xrb`) |
| `use import shapes::circle;` | `lib/shapes/circle.xro` |

## Nagłówki i skompilowane biblioteki

Bibliotekę można rozprowadzać bez kodu źródłowego: nagłówek `lib.xrh` z deklaracjami
i skompilowany `lib.xrb` obok. `xore build --lib` tworzy taki katalog sam:

```sh
$ xore build mylib/main.xore --lib --name mylib
$ cp -r mylib/build/mylib projekt/lib/       # teraz: use import mylib;
```

Plik `.xrh` zawiera same deklaracje — funkcje bez ciała zakończone średnikiem:

```xore
public fn parse(text : str) -> i32;
public struct Config { public verbose : bool }
```

Nagłówek można też dołączyć do modułu dyrektywą `#included <"plik.xrh">;` — kompilator
sprawdzi wtedy, że definicje w module zgadzają się z deklaracjami (E0312).

## Biblioteki C

`extern fn` deklaruje funkcję z biblioteki C. Typy przechodzą do C tak:

| xore | C |
|---|---|
| `i32`, `u64`, `f64`… | `int32_t`, `uint64_t`, `double`… |
| `bool` | `bool` |
| `str` (argument) | `const char *` — wskaźnik na bajty napisu |
| `str` (wynik) | `const char *` zamieniony na napis xore |
| `usize` | wskaźnik (`void *`, `FILE *`…); `0` to `NULL` |
| `mut x : T` | `T *` — adres zmiennej wywołującego |
| `...` | dodatkowe argumenty (jak w `printf`) |

```xore-run
extern fn printf(format : str, ...) -> i32;
extern fn abs(n : i32) -> i32;

fn main() -> unit {
    printf("%d %s\n", abs(-42), "z C");
}
```

```output
42 z C
```

> Literały napisów kończą się bajtem zero, więc można je dawać prosto do C. Napisy złożone
> w czasie działania (np. wycinki) zamienia się na napis C funkcją `xore_c_string(text, length)`
> — zobacz `std::fs` i `std::env`.

**Wrapper biblioteki C** to katalog w `lib/` z trzema plikami: `lib.xrh` (deklaracje `extern fn`
dla xore), `lib.xrb` (kod pomocniczy w C skompilowany przez `clang -c -emit-llvm`) oraz
`lib.link` — argumenty linkera, po jednym w linii:

```text
# lib/gui/lib.link
-lgtk-4
-lgobject-2.0
-lglib-2.0
```

Program, który robi `use import gui;`, zostanie połączony z tymi bibliotekami automatycznie.
Tak samo zbudowane jest jądro systemu z rozdziału „Programy bez systemu”.

# Biblioteka standardowa

Biblioteki dzielą się na dwie:

- **core** — działa wszędzie, także bez systemu operacyjnego,
- **std** — korzysta z biblioteki C, więc działa tylko w programach `exe`.

Moduły `std::io`, `std::rt` i `std::fmt` są wczytywane zawsze (`print` i `f"..."` z nich
korzystają); pozostałe trzeba zaimportować.

## core::math

| nazwa | opis |
|---|---|
| `PI`, `TAU`, `E` | stałe |
| `abs`, `min`, `max`, `clamp` | dla `f64` |
| `pow(base, exponent : i32)` | potęga całkowita |
| `sqrt`, `floor`, `ceil`, `round` | pierwiastek i zaokrąglenia |
| `abs_int`, `min_int`, `max_int` | dla `i64` |
| `gcd(a, b)` | największy wspólny dzielnik (`u64`) |

```xore-run
use import core::math;

fn main() -> unit {
    print(math::sqrt(2.0));
    print(math::floor(-1.5));
    print(math::gcd(48, 36));
}
```

```output
1.41421356237309
-2.0
12
```

## std::io

`print(x)` — wypisuje wartość i nową linię. Bez nowej linii: `write_str`, `write_int`,
`write_uint`, `write_float`, `write_bool`, `write_char`.

## std::env

| funkcja | opis |
|---|---|
| `arg_count() -> usize` | liczba argumentów (z nazwą programu) |
| `arg(index : usize) -> str` | argument; poza zakresem — pusty napis |
| `var(name : str) -> str?` | zmienna środowiskowa |

## std::fs

| funkcja | opis |
|---|---|
| `read_file(path : str) -> str ! str` | cały plik tekstowy |
| `exists(path)`, `is_file(path)`, `is_dir(path)` | sprawdzenie ścieżki |
| `canonicalize(path : str) -> str?` | pełna ścieżka (jak `realpath`) |

## std::fmt i std::rt

`std::fmt` zamienia wartości na tekst dla napisów `f"..."` (`int_text`, `uint_text`,
`float_text`, `bool_text`, `char_text`). `std::rt` obsługuje błędy w czasie działania:
`panic(message)` i `main_failed(message)` — kompilator woła je sam.

# Programy bez systemu

`xore build main.xore --emit elf` buduje statyczny plik ELF, który nie potrzebuje systemu
operacyjnego ani biblioteki C, a `--emit bin` — surowy obraz pamięci. W takich programach
jest tylko biblioteka `core`: nie ma `print`, `f"..."`, plików ani list (nie ma sterty).
Użycie `std` jest błędem E0410.

```xore
use import core::math;

fn main() -> i32 {
    let numbers : [u64; 4] = [6, 7, 27, 97];
    let mut total : i32 = 0;
    for n in numbers {
        total += n as i32;
    }
    total - math::sqrt(9.0) as i32
}
```

Kod `.elf` jest relokowalny (PIC) i przeznaczony dla ogólnego procesora danej architektury
(x86-64, AArch64, RISC-V), więc można go połączyć pod dowolnym adresem i uruchomić na innym
komputerze. Punkt wejścia `_start` ustawia stos i woła `main`.

## Jądro z bootloaderem Limine

Katalog `kernel/` zawiera jądro „Hello, world!” w xore: bootloader Limine ładuje je
w trybie 64-bitowym, a jądro rysuje powitanie na ekranie i wypisuje je na port szeregowy.

```sh
$ kernel/build.sh run          # buduje obraz płyty i uruchamia go w QEMU
$ kernel/build.sh run-uefi     # to samo z UEFI
```

Jak jest zbudowane:

- `main.xore`, `screen.xro`, `font.xro` — jądro w xore: rysowanie pikseli, prostokątów,
  gradientu i tekstu czcionką 8×16,
- `lib/limine/` — wrapper: `lib.xrh` (deklaracje dla xore) i `limine.c` (żądania protokołu
  Limine, włączenie SSE, zapis do pamięci, port szeregowy) skompilowany do `lib.xrb`,
- `linker.ld` — jądro w górnej połowie pamięci (od `0xffffffff80000000`), przekazywany przez
  `--linker-script`.

```xore
use import limine;

fn main() -> i32 {
    limine::serial_init();
    let address : u64 = limine::framebuffer_address();
    let width : u64 = limine::framebuffer_width();
    let pitch : u64 = limine::framebuffer_pitch();
    for x in 0..width {
        // pomarańczowa linia w wierszu 100
        limine::write_u32(address + 100 * pitch + x * 4, 0xffa300);
    }
    limine::halt_forever();
    0
}
```

> Jądro nie powinno wracać z `main` — nie ma dokąd. Kończy pracę, zatrzymując procesor
> (`halt_forever`).

# Czego jeszcze nie ma

Parser rozpoznaje całą składnię xore, ale część konstrukcji nie jest jeszcze tłumaczona na kod.
Kompilator zgłasza je jako błąd E0409 („feature not supported yet”):

- generyki (`fn first<T>(...)`, `struct Box<T>`), traity i `impl Trait for Typ`,
- domknięcia (`|n| n * 2`), typy funkcji (`fn(i32) -> i32`), currying,
- krotki (`(1, "dwa")`), mapy (`{ "a": 1 }`), destrukturyzacja w `let` i `for`,
- wzorce struktur w `match`, nazwy wewnątrz wzorców `|`,
- `async`/`await`,
- metody konwersji ze specyfikacji (`try_as`, `parse`, `to_str`), `?.`,
- wycinki list (`list[1..3]`) — wycinki działają dla napisów,
- zmienne globalne (dlatego jądro Limine używa małego kawałka C).

Ograniczenia obecnej wersji: napisy tworzone w czasie działania programu (np. przez `f"..."`)
nie są zwalniane do jego końca.

# Dodatki

## Słowa kluczowe {-}

`and` `as` `async` `await` `break` `catch` `const` `continue` `crate` `elif` `else` `ensures`
`enum` `extern` `fail` `false` `fn` `for` `if` `impl` `import` `in` `inline` `let` `match`
`mut` `not` `or` `own` `private` `public` `pure` `requires` `return` `self` `Self` `some`
`none` `struct` `trait` `true` `type` `use` `where` `while`

## Kody błędów {-}

| kod | znaczenie |
|---|---|
| E0001–E0099 | lekser: nieznany znak, niezamknięty napis, zły literał… |
| E0100–E0199 | parser: nieoczekiwany token, brak średnika… |
| E0200 / E0201 / E0202 | nie znaleziono modułu / biblioteki / nagłówka |
| E0203 / E0204 / E0205 | nieznana nazwa / podwójna definicja / element prywatny |
| E0300 / E0301 / E0302 | niezgodne typy / brak typu / nieznany typ |
| E0303 / E0304 / E0305 | zły operator dla typu / złe rzutowanie / literał poza zakresem |
| E0306 / E0307 / E0308 / E0309 | liczba argumentów / brak pola / brak metody / brak pól struktury |
| E0310 / E0311 / E0312 | nieobsłużony błąd / błąd w funkcji bez błędów / nagłówek ≠ definicja |
| E0400 / E0401 / E0402 | przypisanie do niezmiennej / zły cel przypisania / `break` poza pętlą |
| E0403 / E0404 / E0405 | instrukcja poza funkcją / niepełny `match` / `else` nie wychodzi |
| E0406 / E0407 / E0408 | wywołanie nie-`pure` w `pure` / brak `main` / zły `main` |
| E0409 / E0410 / E0411 / E0412 | jeszcze nieobsługiwane / brak `std` / zły argument nazwany / zły argument `mut` |
| E0413 / E0414 / E0415 | użycie po przeniesieniu / nie można przenieść / zmiana pożyczonej |
| E0500 / E0501 | błąd linkowania / błąd generowania kodu |

Pełny opis każdego kodu: `xore explain KOD`.

## Kolejność operatorów {-}

Od najsłabiej do najmocniej wiążących (operatory dwuargumentowe łączą się od lewej):

| poziom | operatory | przykład |
|---|---|---|
| 1 | `\|>` | `xs \|> f() \|> g()` |
| 2 | `catch` | `divide(a, b) catch 0.0` |
| 3 | `..` `..=` | `0..n + 1` |
| 4 | `??` | `maybe ?? 42` |
| 5 | `or` | |
| 6 | `and` | |
| 7 | `not` | `not a == b` to `not (a == b)` |
| 8 | `==` `!=` `<` `<=` `>` `>=` | |
| 9 | `\|` (bitowe) | |
| 10 | `^` | |
| 11 | `&` | |
| 12 | `<<` `>>` | |
| 13 | `+` `-` | |
| 14 | `*` `/` `%` | |
| 15 | `as` | `a * b as f64` to `a * (b as f64)` |
| 16 | `-x` `~x` | |
| 17 | `**` (łączne od prawej) | `-2 ** 2` to `-(2 ** 2)` |
| 18 | `f()` `a[i]` `.pole` `.metoda()` `?` | |
