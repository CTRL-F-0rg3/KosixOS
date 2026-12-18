---
title: Podręcznik portowania
subtitle: Przenoszenie programów i bibliotek na KosixOS: cross-toolchain, musl z warstwą KosixOS, przepisy portów, łaty, dynamiczne linkowanie i znane ograniczenia.
kicker: Podręcznik 4 · Porty
---

# Jak działają porty

Programy z innych systemów (vim, Neovim, tcc, Lua, Rust, Java, VLC) trafiają do KosixOS jako **porty**: przepis w `ports/<nazwa>/recipe.sh` pobiera źródła, nakłada łaty i buduje je cross-toolchainem dla targetu `x86_64-kosix`. Wynik ląduje w `build/root` (pliki obrazu) i `build/sysroot` (nagłówki i biblioteki dla kolejnych portów).

```sh
just ports              # wszystkie porty w kolejności zależności
just ports vim nvim     # wybrane porty
just ports-check        # które porty opcjonalne nie są zbudowane
just iso                # obraz z portami
```

Porty nie są częścią drzewa git: źródła są pobierane z sieci i sprawdzane sumą SHA-256, a wyniki leżą w `build/`.

## Biblioteka C: musl + warstwa KosixOS

Programy C używają **musl 1.2.5** z nakładką `ports/musl/overlay/src/kosix`, która zamienia wywołania POSIX na mechanizmy KosixOS:

| Plik nakładki | Co implementuje |
|---|---|
| `syscall.c`, `kosix_impl.h` | tłumaczenie wywołań Linuksa na wywołania i schematy KosixOS |
| `path.c`, `dir.c` | ścieżki ze schematami, katalog bieżący, `opendir`/`readdir` |
| `spawn.c` | `fork`, `exec`, `posix_spawn` z dziedziczeniem deskryptorów |
| `fdflags.c` | `FD_CLOEXEC`, `O_NONBLOCK` (emulowany przez poll) |
| `signal.c` | sygnały synchroniczne z wyjątków procesora |
| `net.c` | gniazda BSD TCP/UDP przez `net:tcp`/`net:udp`, `getaddrinfo` |
| `unix.c` | gniazda Unix i `socketpair` przez `piped` |
| `epoll.c` | emulacja `epoll` na poll |
| `memfd.c`, `shared_map.c` | `memfd_create`, mapowania współdzielone |
| `tty.c` | termios, rozmiar terminala, grupa pierwszoplanowa |
| `dlfo.c` | `dlopen`, `dl_iterate_phdr` dla dynamicznego linkera |

## Toolchain

`just ports-toolchain` (wołane też przez `just std`) buduje musl i nakładki na gcc hosta w `build/toolchain/bin`:

| Narzędzie | Do czego |
|---|---|
| `x86_64-kosix-gcc`, `-g++`, `-cc`, `-c++` | programy statyczne (domyślnie) |
| `x86_64-kosix-dynamic-gcc`, `-dynamic-g++` | programy i biblioteki dynamiczne (`ld-musl` jako interpreter) |
| `x86_64-kosix-ar`, `-ld`, `-nm`, `-strip`, `-objcopy`, `-readelf` | binutils hosta pod nazwą targetu |
| `build/toolchain/lib/kosix.cmake` | plik toolchainu CMake (funkcja `cross_cmake`) |

Sysroot z nagłówkami i bibliotekami to `build/sysroot`; `libkosix` i `libsys` instalują się tam razem z nagłówkami `kosix/*.h` i `sys/*.hpp`.

# Przepis portu

## Struktura katalogu

```text
ports/<nazwa>/
  recipe.sh       # wymagany: zmienne i funkcja build()
  patches/*.patch # opcjonalne łaty (patch -p1), nakładane alfabetycznie
  overlay/        # opcjonalne pliki kopiowane na źródła
```

## Przykład: program z autotools

```sh
VERSION=1.2.3
URL=https://example.org/foo-$VERSION.tar.gz
SHA256=0000000000000000000000000000000000000000000000000000000000000000
STAGE=$ROOT/build/root

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" foo-$VERSION)
	overlay foo "$src"
	cd "$src"
	cross_env
	./configure --host=x86_64-linux-musl --build="$(gcc -dumpmachine)" --prefix=/usr \
		--disable-nls --disable-shared >/dev/null
	make -j"$JOBS" >/dev/null
	make DESTDIR="$STAGE" install >/dev/null
}
```

Następnie dopisz `foo` do tablicy `order` w `ports/build.sh` (po portach, od których zależy), a jeśli port ma być sprawdzany przy budowaniu obrazu, do listy w przepisie `ports-check` w `justfile`.

> **Wskazówka:** `--host=x86_64-linux-musl` jest celowe: skrypty `configure` nie znają KosixOS, a warstwa musl udaje Linuksa na tyle, że testy przechodzą. Testy, których nie da się uruchomić przy cross-kompilacji, ustawia się zmiennymi `ac_cv_*` (zob. `ports/vim/recipe.sh`).

## Funkcje pomocnicze (ports/common.sh)

| Funkcja / zmienna | Działanie |
|---|---|
| `fetch URL SHA256` | pobiera do `build/ports/src` (raz), sprawdza sumę, zwraca ścieżkę |
| `unpack ARCHIWUM KATALOG` | rozpakowuje do `build/ports/work`, zwraca katalog źródeł |
| `overlay NAZWA DOCEL` | kopiuje `overlay/` i nakłada `patches/*.patch` |
| `cross_env` | ustawia `CC`, `AR`, `RANLIB`, `STRIP`, `CFLAGS`, wyłącza `pkg-config` |
| `cross_cmake SRC DIR [opcje]` | konfiguruje, buduje i instaluje projekt CMake do sysroot |
| `compile_archive ARCH OBJDIR pliki.c…` | kompiluje pliki i pakuje do biblioteki statycznej |
| `log`, `stamp`, `built` | komunikat, znacznik zbudowania, sprawdzenie znacznika |
| `$ROOT`, `$PORTS`, `$BUILD`, `$SRC`, `$WORK` | katalogi repozytorium i budowania |
| `$SYSROOT`, `$TOOLS`, `$TARGET`, `$JOBS` | sysroot, toolchain, `x86_64-kosix`, liczba rdzeni |

Biblioteki instaluj do `$SYSROOT` (dla kolejnych portów), a programy i dane do `build/root` (do obrazu).

## Łaty

Łaty trzymaj małe i opisane nazwą pliku (`0001-kosix-brak-timer_create.patch`). Lepiej dodać brakującą funkcję do nakładki musl niż łatać ją w każdym porcie: jeśli coś przyda się więcej niż jednemu programowi, należy do `ports/musl/overlay`.

# Duże porty: środowisko Alpine

Projektów, których nie da się rozsądnie zbudować cross-toolchainem (Servo, Wine, `kosix-fetch`), nie buduje się przepisem `recipe.sh`, tylko własnym skryptem `build.sh`. Skrypt `ports/servo/alpine.sh` uruchamia polecenie w kontenerze Alpine Linux (`bwrap`, katalog `build/alpine`, repozytorium zamontowane jako `/kosix`), gdzie dostępne są gotowe pakiety (`apk add`) i natywne kompilatory dla musl:

```sh
ports/servo/alpine.sh "apk add build-base && cd /kosix/userspace/kosix-fetch && cargo build --release --target x86_64-unknown-linux-musl"
```

Programy zbudowane dla `x86_64-linux-musl` mogą wykonywać surowe wywołania systemowe Linuksa (bez przechodzenia przez funkcje musl). Nakładka musl rejestruje dla nich dyspozytora (`SYS_FOREIGN_ENTRY`): jądro przekazuje takie wywołanie do `__kosix_foreign_syscall`, który tłumaczy je tak samo jak zwykłe wywołania musl.

# Dynamiczne linkowanie

Domyślnie porty linkuje się statycznie. Programy, które ładują wtyczki (`dlopen`) albo dzielą biblioteki, buduje się wrapperem `x86_64-kosix-dynamic-gcc`: interpreterem ELF jest `/lib/ld-musl-x86_64.so.1`, a biblioteki szuka się w `/usr/lib`. Przykład i test: `userspace/c/tests/dynamic` (`test-dynamic`).

```sh
x86_64-kosix-dynamic-gcc -fPIC -shared plugin.c -o libplugin.so
x86_64-kosix-dynamic-gcc main.c -o program -L. -lplugin
```

# Rust

## Programy Rust std

Rust std dla KosixOS to target `userspace/std/x86_64-unknown-kosix.json` (musl + nakładka KosixOS, `build-std` przez `RUSTC_BOOTSTRAP=1`, linker `x86_64-kosix-gcc`). Crate'y z crates.io, które działają na Linuksie z musl i nie używają asemblera ani `libc` w nietypowy sposób, zwykle kompilują się bez zmian. Budowanie: patrz [Podręcznik aplikacji](aplikacje.md#rust-std).

## rustc i cargo w systemie

Port `rust` umieszcza w obrazie oficjalne binarki rustc i cargo dla musl wraz z `~/.cargo/config.toml`, więc `cargo build` i `cargo run` działają w samym KosixOS. Jest to port bazowy: `just iso` dobudowuje go, jeśli go brakuje.

# Stan portów

| Port | Stan | Uwagi |
|---|---|---|
| `musl`, `toolchain` | działa | podstawa wszystkich portów C |
| `ncurses`, `vim` | działa | |
| `nvim` (+ `libuv`, `lua51`, `lpeg`, `luv`, `msgpack`, `unibilium`, `libvterm`, `treesitter`) | działa | libuv z łatą backendu posix-poll |
| `tinycc` | działa | `cc` w systemie, kompiluje programy z `libkosix` |
| `libkosix`, `sys` | działa | biblioteki C i C++ systemu, testy `test-*`, gra `krypta`, `sysgallery` |
| `rust` | działa | rustc i cargo w systemie |
| `java` | działa | Temurin 25: `java`, `javac`, `jshell` (`--execution local`), `jar` |
| `minecraft` | działa | `just minecraft`: SDL3 z backendem `kosix`, OpenAL, nakładka glibc |
| `ffmpeg`, `vlc-kosix` | w budowie | moduły VLC: obraz przez `kx_window`, dźwięk do `audio:pcm` |
| `servo` | w budowie | `just browser`, budowany w środowisku Alpine; potrzebuje TLS, renderowania GL, pełnego libstdc++ |
| `wine` | eksperymentalny | `ports/wine/build.sh`: Wine z pakietów Alpine i własny loader |

# Ograniczenia, które trzeba znać

| Brak | Skutek dla portu | Obejście |
|---|---|---|
| asynchroniczne sygnały (`kill`/`tkill` między wątkami) | programy przerywające wątki sygnałem nie działają | flagi i futeksy zamiast sygnałów |
| copy-on-write przy `fork` | `fork` dużego procesu kopiuje całą pamięć | `posix_spawn` zamiast `fork`+`exec` |
| mapowanie plików na żądanie (page cache) | `mmap` pliku wczytuje go od razu | czytanie przez `read` |
| `listen`/`accept`, IPv6, TLS | brak serwerów sieciowych i HTTPS | klient TCP/UDP działa |
| pełny libstdc++ (wyjątki, RTTI) | duże projekty C++ (LLVM, WebKit) | `-fno-exceptions -fno-rtti` |
| `timer_create`, `setpgid` | | wyłączać w `configure` (`ac_cv_*`) |

Lista zmienia się szybko: aktualny stan fundamentów systemu jest w `TODO.md`. Każdą nową funkcję warstwy musl sprawdzaj programem testowym w `userspace/c/tests` (wzorem `threads`, `pipes`, `fork`, `signals`, `net`).

# Licencje portów

Port zachowuje licencję oryginału. Łaty i nakładki w `ports/` są częścią KosixOS. Nie umieszczaj w repozytorium plików, których licencja nie pozwala na redystrybucję (np. plików gry Minecraft: `just minecraft-gra` pobiera je tylko do własnego obrazu).
