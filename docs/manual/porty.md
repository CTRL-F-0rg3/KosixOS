---
title: Podręcznik portowania
subtitle: Przenoszenie programów i bibliotek na KosixOS: cross-toolchain, musl z warstwą KosixOS, przepisy portów, łaty, dynamiczne linkowanie i znane ograniczenia.
kicker: Podręcznik 4 · Porty
---

# Jak działają porty

> **Uwaga:** porty Java, Minecraft, VLC, FFmpeg, Servo, Wine, RustPython, tcc, `sys` i `libkosix` są w archiwum (`ports/archiwe`). `bash ports/build.sh <nazwa>` dalej je buduje, ale nie ma ich w obrazie systemu. Testy C i C++ buduje port `c-tests`.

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

KosixOS ma własny target GCC i binutils: `x86_64-kosix` (kanonicznie `x86_64-pc-kosix`). Nie jest to gcc hosta udający inny system ani kompilator dla `x86_64-linux-musl`, tylko GCC 16.2.0 i binutils 2.47 z dopisanym systemem operacyjnym KosixOS. Kompilator definiuje `__kosix__` i `__unix__` (nie `__linux__`), linkuje z musl z sysroot, a programy dynamiczne dostają interpreter `/lib/ld-musl-x86_64.so.1`. Dzięki temu w KosixOS działa pełny C++: libstdc++ z wyjątkami, RTTI, `std::thread`, `thread_local` i `std::filesystem`.

```sh
just ports-toolchain        # musl, binutils, gcc i nakładki, jeśli ich brakuje
bash ports/build.sh binutils gcc toolchain   # przebudowanie wprost
```

Kolejność budowania wynika z zależności: najpierw `musl` (nagłówki, `crt1.o`, `libc.so` w `build/sysroot`), potem `binutils` (asembler i linker targetu), potem `gcc` (kompilator, libgcc, libstdc++), na końcu `toolchain` (krótkie nazwy i plik CMake). Wszystko instaluje się w `build/cross`, źródła są weryfikowane sumą SHA-256 z przepisu (sumy zostały ustalone po sprawdzeniu podpisów GPG z keyringu GNU).

### Łaty binutils (`ports/binutils/patches/0001-kosix-target.patch`)

| Plik | Zmiana |
|---|---|
| `config.sub` | `kosix*` na liście znanych systemów, więc `x86_64-kosix` staje się `x86_64-pc-kosix` |
| `bfd/config.bfd` | format obiektów: ELF64 x86-64 (`x86_64_elf64_vec`), dodatkowo ELF32 |
| `gas/configure.tgt` | asembler w formacie ELF bez dodatków Linuksa |
| `ld/configure.tgt` | linker z emulacją `elf_x86_64` |

### Łaty GCC (`ports/gcc/patches/`)

| Plik | Zmiana |
|---|---|
| `config.sub` | `kosix*` jako system operacyjny |
| `gcc/config.gcc` | blok `*-*-kosix*` (GNU as i ld, `__cxa_atexit`, `stdint.h` z GCC opakowujący musl, `t-slibgcc`, czyli sterownik wie o `libgcc_s` i przy `-static` dokłada `libgcc_eh`, opcje z `kosix.opt`) i blok `x86_64-*-kosix*` (ELF x86-64 + `kosix.h`) |
| `gcc/config/kosix.h` | makra preprocesora (`__kosix__`, `__unix__`), pliki startowe (`crt1.o`, `crti.o`, `crtbegin*.o`), `-lc`, dynamiczny linker `/lib/ld-musl-x86_64.so.1`, `--eh-frame-hdr`, rozmiar strony 4 KiB, ochrona stosu z libc, sekcja `.note.GNU-stack` (stos niewykonywalny) w każdym obiekcie, `-D_GNU_SOURCE` dla C++ (tak jak g++ na innych systemach z libstdc++: nagłówki libstdc++ korzystają z `gmtime_r`, `strtold_l` i podobnych funkcji, które musl pokazuje dopiero przy `_GNU_SOURCE`) |
| `gcc/config/kosix.opt`, `.opt.urls` | opcje sterownika `-pthread` i `-rdynamic` |
| `gcc/configure.ac`, `gcc/configure` | musl w KosixOS ma `dl_iterate_phdr`, więc unwinder szuka tablic `.eh_frame_hdr` w załadowanych obiektach |
| `libgcc/config.host` | pliki `crtbegin/crtend` (też `crtbeginT.o` dla programów statycznych), `libgcc_s.so.1` z wersjonowaniem symboli, unwinder oparty na `dl_iterate_phdr` |
| `libgcc/unwind-dw2-fde-dip.c` | włączenie tego unwindera dla `__kosix__` |
| `libstdc++-v3/crossconfig.m4` | gałąź `*-kosix*`: funkcje libc i matematyczne są sprawdzane testami linkowania z musl KosixOS, a nie przepisywane z listy dla Linuksa |
| `libstdc++-v3/configure.host` | ogólne (`os/generic`) definicje `ctype`, tak jak dla musl |
| `libtool.m4` | libtool zna KosixOS: nazwy bibliotek `libX.so.N`, interpreter `ld-musl`, biblioteki współdzielone C i C++ (bez tego libstdc++ powstawało tylko jako `.a`) |
| `libatomic/configure.tgt` | KosixOS jako system POSIX, więc powstaje `libatomic` (atomowe operacje większe niż 8 bajtów) |
| `fixincludes/mkfixinc.sh` | nagłówki musl nie wymagają poprawiania |
| `0002-regenerate-configure.patch` | `configure` libstdc++ i libatomic przegenerowane dokładnie autoconfem 2.69 (wymaganym przez GCC) z nowych `crossconfig.m4` i `libtool.m4` |

### Nazwy używane przez przepisy

`ports/toolchain` tworzy w `build/toolchain/bin` krótkie nazwy wołające kompilator z `build/cross`:

| Narzędzie | Do czego |
|---|---|
| `x86_64-kosix-gcc`, `-g++`, `-cc`, `-c++` | programy statyczne (`-static`) |
| `x86_64-kosix-dynamic-gcc`, `-dynamic-g++` | programy i biblioteki dynamiczne (`ld-musl` jako interpreter) |
| `x86_64-kosix-ar`, `-as`, `-ld`, `-nm`, `-strip`, `-objcopy`, `-readelf` | binutils targetu z `build/cross/bin` |
| `build/toolchain/lib/kosix.cmake` | plik toolchainu CMake z `CMAKE_SYSTEM_NAME Kosix` i opisem platformy `cmake/Platform/Kosix.cmake` (funkcja `cross_cmake`) |

Biblioteki uruchomieniowe kompilatora (`libstdc++.so.6`, `libgcc_s.so.1`, `libatomic.so.1`) przepis `gcc` kopiuje do `build/root/usr/lib`, więc programy C++ linkowane dynamicznie działają w systemie bez dodatkowych kroków. Sysroot z nagłówkami i bibliotekami to `build/sysroot`; `libkosix` i `libsys` instalują się tam razem z nagłówkami `kosix/*.h` i `sys/*.hpp`.

### Test

`test-cxx` i `test-cxx-dynamic` (`userspace/c/tests/cxx.cpp`, budowane przez port `libkosix`) sprawdzają w KosixOS: wyjątki przez 32 ramki stosu, `dynamic_cast` i `typeid`, `std::thread` z `mutex` i `atomic`, `thread_local`, przenoszenie wyjątku między wątkami, `std::filesystem` z `fstream` oraz `std::chrono` ze `sleep_for`. Każdy punkt wypisuje `ok` albo `BŁĄD`. Sprawdzone 18.12.2026 w QEMU (KVM, 4 procesory): wszystkie punkty `ok` w obu wersjach, a dotychczasowe `test-threads`, `test-fork`, `test-dynamic` i `test-pipes` przechodzą po przebudowie nowym kompilatorem.

### Porty przeniesione z „udawanego Linuksa”

Stary toolchain był gcc hosta z plikiem specs i definiował `__linux__`, więc każdy port C kompilował się tak, jakby działał w Linuksie. Po przejściu na target `x86_64-kosix` porty zobaczyły prawdziwy system i trzeba było dopisać im KosixOS tam, gdzie wcześniej korzystały z gałęzi linuksowych:

| Port | Zmiana | Dlaczego |
|---|---|---|
| `tinycc` | `ports/archiwe/tinycc/patches/0001-kosix-target.patch`, w przepisie `--targetos=Kosix` | tcc sam definiował `__linux__` w programach, które kompiluje. Łata dodaje system `Kosix` do `configure` (bez `-ldl`, interpreter `/lib/ld-musl-x86_64.so.1`), w `tcc.h` wyłącza `TARGETOS_Linux`, w `tccpp.c` predefiniuje `__kosix__` i `__unix__`, w `include/tccdefs.h` dopisuje `__kosix__` do warunków typów (`long` 64-bitowy, `wchar_t`, `HUGE_VAL`), a `tcc -v` i trójka celu mówią `KosixOS`/`kosix` |
| `nvim` | `ports/nvim/patches/0002-kosix-process-children.patch` | `os_proc_children` (lista procesów potomnych, używana przy zamykaniu terminala i `jobstop`) miał gałęzie tylko dla Linuksa (`/proc`), BSD i macOS. Gałąź `__kosix__` czyta `sys:/proc`, gdzie każdy wiersz zaczyna się od `PID PPID`, zbiera dzieci podanego procesu i zwraca błąd, gdy proces nie istnieje |
| `libuv` | z przepisu usunięte `-U__linux__ -U__linux -Ulinux` | wcześniej trzeba było ręcznie skasować makra Linuksa, żeby libuv nie wybrało `epoll` i `linux.c`. Teraz kompilator ich nie definiuje, a libuv sam wybiera `unix/kosix.c` z backendem `posix-poll` |
| `libkosix`, `sys` | usunięty `userspace/c/libkosix/src/cxxrt.cpp`, z przepisów zniknęło `-nostdlib++`, `sys/base.hpp` zawsze dołącza `<new>` | dotąd C++ w KosixOS miał tylko własny szczątkowy runtime (`operator new/delete`, `__cxa_pure_virtual`), bez wyjątków i biblioteki standardowej. Teraz programy C++ linkują się z libstdc++ z GCC targetu, więc ten plik był zbędny. Podgląd w KosixOS Studio (`tools/studio/kstudio/preview.py`) nie potrzebuje już `-DSYS_HOSTED` |
| `vim`, `msgpack` | bez zmian | jedyne odwołania do `__linux__` to obejścia błędów Linuksa i `has("linux")`; musl udostępnia POSIX bez dodatkowych makr |

Sprawdzone 18.12.2026 w QEMU: `tcc -run` i `tcc -o` kompilują program, w którym `__kosix__` jest zdefiniowane, a `__linux__` nie; nvim uruchamia się, `has("linux")` zwraca 0, a `vim.loop.os_uname().sysname` zwraca `KosixOS`; `sysgallery` (C++ z libsys i libstdc++) działa; `test-cxx` przechodzi.

### Ograniczenia

- `musl` wciąż buduje się gcc hosta (dla procesora `x86_64`, bez nagłówków Linuksa); po zbudowaniu GCC można go przebudować kompilatorem targetu.
- Brak `libsanitizer`, `libgomp` (OpenMP), `libquadmath` i prekompilowanych nagłówków libstdc++.
- Odwijanie stosu przez ramki sygnałów (`MD_FALLBACK_FRAME_STATE_FOR`) nie jest opisane, więc wyjątek nie przejdzie przez handler sygnału.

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

# OpenJDK (port `java`)

Java w KosixOS to OpenJDK 27.0.1.1 (`jdk27u`, tag `jdk-27.0.1.1-ga`) zbudowany ze źródeł dla targetu `x86_64-kosix`. Dotąd obraz zawierał gotowy Temurin 25 dla Alpine Linux, który działał tylko dzięki temu, że warstwa musl udawała Linuksa. Teraz KosixOS jest w OpenJDK osobnym systemem: `os.name` to `KosixOS`, plik `release` ma `OS_NAME="KosixOS"`, a kod zależny od systemu ma własne gałęzie `KOSIX`/`__kosix__` zamiast linuksowych.

## Jak przebiega budowanie

Przepis `ports/archiwe/java/recipe.sh` (`bash ports/build.sh java`) wykonuje kolejno:

| Krok | Funkcja | Co robi |
|---|---|---|
| 1 | `check_boot_jdk` | sprawdza, czy na hoście jest JDK 27 (`BOOT_JDK`, domyślnie `/usr/lib/jvm/java-27-openjdk`, np. `pacman -S jdk-openjdk`). OpenJDK N kompiluje się JDK N−1 albo N |
| 2 | `host_zip` | buduje Info-ZIP 3.0 ze źródeł do `build/host-tools/bin/zip`, bo `configure` go wymaga |
| 3 | `unpack` + `overlay` | rozpakowuje źródła, kopiuje `ports/archiwe/java/overlay` (nowe pliki) i nakłada `ports/archiwe/java/patches/*.patch` (zmiany w plikach upstream) |
| 4 | `jdk_headers` | wypakowuje same nagłówki fontconfig 2.15.0 i CUPS 2.4.11. JDK kompiluje się z nimi, ale bibliotek nie potrzebuje (otwiera je przez `dlopen`, gdy są) |
| 5 | `build_host_jdk` | buduje z tego samego drzewa zwykły JDK dla hosta (Linux) w `build/ports/work/jdk-host`. To tzw. *build JDK*: `jlink` przyjmuje moduły tylko z identycznej wersji, a `configure` OpenJDK nie potrafi sam zbudować build JDK, gdy system hosta i celu się różnią (flagi `-DLINUX`/`-DKOSIX` liczy wtedy dla celu) |
| 6 | `build_jdk` | `configure --openjdk-target=x86_64-kosix --with-sysroot=build/sysroot --with-build-jdk=…`, potem `make images` |
| 7 | `install_jdk` | kopiuje obraz do `/usr/lib/jvm/java-27` bez `jmods`, `src.zip`, `man` i `demo` (181 MB) i usuwa stare `/usr/lib/jvm/java-25` |
| 8 | `install_launchers`, `build_app` | `launcher.c` jako `java`, `javac`, `jar`, `jshell` (`--execution local`), `javap` oraz `snake`, `kalkulator`, `minecraft` (uruchamiają `/usr/share/java/<nazwa>.jar`) |

Opcje `configure` wspólne dla obu JDK są w tablicy `JDK_OPTIONS`: tylko tryb bez ekranu AWT (`--enable-headless-only`), maszyna `server`, biblioteki graficzne dołączone do JDK (`--with-freetype=bundled` i podobne), wersja `27.0.1.1+-kosix` z producentem `KosixOS`. Cel ma dodatkowo wyłączone JFR, DTrace i Shenandoah. Pełne budowanie trwa około godziny na 4 rdzeniach, z czego połowa przypada na build JDK.

Binarki są dynamiczne: interpreter `/lib/ld-musl-x86_64.so.1`, jedyna zależność to `libc.so`. libstdc++ jest dołączone statycznie do `libjvm.so`. Programy w `bin/` mają `RPATH $ORIGIN:$ORIGIN/../lib`.

## Łaty

Łaty powstają z roboczego repozytorium git (`git diff` względem czystych źródeł). Nowe pliki leżą w `ports/archiwe/java/overlay` w tych samych ścieżkach co w źródłach JDK.

### `0001-kosix-build-system.patch` (autoconf i make)

| Plik | Zmiana |
|---|---|
| `make/autoconf/build-aux/autoconf-config.sub` | `kosix*` jako znany system, więc `x86_64-kosix` jest poprawną trójką |
| `make/autoconf/platform.m4` | `*kosix*` → `OPENJDK_TARGET_OS=kosix`, typ `unix`, libc `musl`; `RELEASE_FILE_OS_NAME=KosixOS` |
| `make/autoconf/flags-cflags.m4` | dla kosix: `-DKOSIX -D_GNU_SOURCE` (hotspot) i `-D_GNU_SOURCE -D_REENTRANT` (biblioteki JDK) |
| `make/autoconf/flags-ldflags.m4`, `toolchain.m4`, `lib-bundled.m4`, `lib-std.m4` | kosix korzysta z tych samych ustawień co Linux: `-Wl,-O1`, `objcopy`, `HAVE_UNISTD_H` w zlib, statyczne libstdc++ |
| `make/hotspot/lib/CompileJvm.gmk`, `JvmOverrideFiles.gmk` | skrypt wersji symboli `libjvm.so` i flagi fdlibm jak w Linuksie |
| `make/hotspot/gensrc/GensrcAdlc.gmk` | `adlc` (generator kodu maszynowego C2) dostaje `-DKOSIX=1` |
| `make/common/modules/LauncherCommon.gmk` | `LDFLAGS_kosix`: programy w `bin/` szukają `libjli.so` w `$ORIGIN/../lib` |
| `make/modules/java.desktop/Gensrc.gmk` | generowanie klas `sun.awt.X11` (potrzebnych do kompilacji `java.desktop`) także dla kosix |
| `make/modules/java.desktop/Lib.gmk`, `lib/AwtLibraries.gmk` | bez `libjsound` (brak urządzeń `javax.sound`), bez plików X11/CUPS w `libawt`, `libjawt` z `-DHEADLESS` |
| `make/modules/jdk.attach/Lib.gmk` | bez `libattach` (patrz ograniczenia) |
| `make/modules/jdk.net/Lib.gmk` | bez `libextnet`: KosixOS nie ma rozszerzonych opcji gniazd (`TCP_KEEPIDLE` i podobne), więc `jdk.net.ExtendedSocketOptions` korzysta z domyślnej implementacji |
| `make/data/charsetmapping/stdcs-kosix` (nakładka) | lista kodowań w `java.base`, taka sama jak dla Linuksa |

### `0002-kosix-hotspot.patch` i `src/hotspot/os/kosix`, `src/hotspot/os_cpu/kosix_x86`

Hotspot dostał własną warstwę systemu `os/kosix` (wyprowadzoną z `os/bsd`, bez kodu macOS) i warstwę procesora `os_cpu/kosix_x86` (z `linux_x86`: obsługa sygnałów, kontekst `ucontext`, `SafeFetch`, operacje atomowe). Najważniejsze funkcje `os_kosix.cpp`:

| Funkcja | Implementacja w KosixOS |
|---|---|
| pamięć fizyczna i wolna, czas działania | `sysinfo()` |
| liczba procesorów | `sysconf(_SC_NPROCESSORS_CONF)` |
| identyfikator wątku | `gettid()` |
| czas CPU wątku | `pthread_getcpuclockid` + `clock_gettime`; wymagany przez G1 (bez niego JVM kończy się błędem „G1 requires cpu time gathering support”) |
| stos wątku | `pthread_getattr_np` + `pthread_attr_getstack` |
| lista bibliotek (`hs_err`, `jcmd`) | `dl_iterate_phdr` |
| uid procesu | `kx_proc_info` z libkosix |
| `java.home` | ścieżka `libjvm.so` (`dladdr` + `realpath`) minus `lib/server/libjvm.so` |
| opis systemu w `hs_err` | `uname` |
| nazwa wątku, NUMA, duże strony | brak (puste funkcje) |

Zmiany we wspólnym kodzie hotspota to dopisanie `KOSIX` do warunków, które dotąd znały tylko Linuksa, BSD i AIX: makra `KOSIX_ONLY`/`NOT_KOSIX` (`macros.hpp`), klasa `os::Kosix` (`os.hpp`), semafory POSIX (`semaphore.hpp`), `pthread` w `mutex.hpp`, `park.hpp`, `threadCrashProtection.hpp`, typy w `globalDefinitions_gcc.hpp`, `adlc.hpp`, `ostream.cpp`, `/bin/sh -c` w `vmError.cpp`, nazwa handlera sygnałów `JVM_handle_kosix_signal` (`signals_posix.cpp`), typ wektora `mincore` (`os_posix.cpp`) i `SUPPORT_RESERVED_STACK_AREA` dla x86 (`globalDefinitions_x86.hpp`).

### `0003-kosix-java-base.patch` i `src/java.base/kosix`

| Element | Implementacja |
|---|---|
| `jdk.internal.util.OperatingSystem` | nowa wartość `KOSIX`, `isKosix()`; `PlatformProps` ustawia ją, gdy system celu to kosix |
| selektor NIO (`DefaultSelectorProvider`) | `PollSelectorProvider` na `poll()` (KosixOS nie ma epoll ani kqueue) |
| poller wątków wirtualnych (`KosixPoller`, `DefaultPollerProvider`) | zbiór jednorazowych rejestracji i `poll()` w plasterkach po 100 ms, budzony przez potok |
| kanały asynchroniczne (`KosixAsynchronousChannelProvider`, `KosixPollPort`) | port oparty na `poll()` z potokami budzenia i sterowania, jak `Port` w innych systemach |
| system plików (`KosixFileSystemProvider`, `KosixFileSystem`, `KosixFileStore`, `KosixNativeDispatcher`) | jeden punkt montowania `/` (`kosixfs`, numer urządzenia z `stat("/")`); `WatchService` sprawdza zmiany cyklicznie (`PollingWatchService`) |
| `ProcessHandle` (`ProcessHandleImpl_kosix.c`) | dzieci, rodzic, czas startu i czas CPU z `kx_proc_info`, czas uruchomienia systemu z `kx_sysinfo`; użytkownik z `getpwuid`, polecenie to nazwa procesu |
| `ProcessImpl.java` | KOSIX w tych samych gałęziach co Linux (potoki, `destroy`) |
| `childproc.c` | zamykanie deskryptorów w procesie potomnym pętlą do `RLIMIT_NOFILE` (256) zamiast czytania `/proc/self/fd` |
| `NetworkInterface.c` | gałąź `__kosix__` czyta `net:/interfaces` z netd (nazwa, MAC, stan łącza, IPv4, prefiks); MTU 1500 (`lo`: 65536), flagi `UP`/`RUNNING`/`LOOPBACK`/`BROADCAST`; bez IPv6 |
| `PortConfig.java` | porty efemeryczne 49152–65535, jak w netd |
| `NativeThread.c` | sygnał przerywania `SIGRTMAX - 2` |
| `java_md.c` (`libjli`) | ścieżka programu z `/proc/self/exe` |
| `UnixNativeDispatcher.c` | `openat`, `fstatat`, `fdopendir` wołane bezpośrednio (musl 1.2.5 nie ma wariantów `*64`, których Linux szuka przez `dlsym`) |
| `io_util_md.c`, `java_props_md.c`, `TimeZone_md.c`, `DatagramChannelImpl.c` | brakujące nagłówki i gałęzie `__kosix__` (np. `FIONREAD`, kodowanie Unicode z `__BYTE_ORDER__`) |

### `0004-kosix-desktop-management.patch`

| Plik | Zmiana |
|---|---|
| `fontpath.c` | znany katalog czcionek `/usr/share/fonts` (Noto Sans) |
| `j2d_md.h` | `<stdint.h>` dla `intptr_t` |
| `OperatingSystemImpl.c` (`jdk.management`) | swap z `sysinfo`, liczba otwartych deskryptorów pętlą `fcntl`, rozmiar przydzielonej pamięci wirtualnej niedostępny (−1) |
| `UnixOperatingSystem.c` (nakładka) | obciążenie CPU procesu z różnic `cpu_ns` w `kx_proc_info` |
| `AttachProviderImpl.java` (nakładka, `jdk.attach`) | zawsze `AttachNotSupportedException` |

## Zmiany w KosixOS potrzebne do portu

Port nie obchodzi braków systemu. Tam, gdzie JDK potrzebował informacji, których KosixOS nie udostępniał, zostały dodane do systemu:

| Miejsce | Zmiana |
|---|---|
| jądro (`kernel/src/proc/proc.c`, `sys.c`) | `proc_cpu_ns`: `cpu_ns` w `SYS_PROC_INFO` to suma wszystkich wątków procesu razem z zakończonymi (`exited_exec`), a nie tylko wątku głównego; nazwa procesu dynamicznego pochodzi od programu, nie od `ld-musl` |
| musl (`ports/musl/overlay/src/kosix/syscall.c`) | zegary `CLOCK_THREAD_CPUTIME_ID`, `CLOCK_PROCESS_CPUTIME_ID` i zegary z `pthread_getcpuclockid`/`clock_getcpuclockid` przez `SYS_SCHED_GET` i `SYS_PROC_INFO` (wcześniej zwracały czas monotoniczny); prawdziwe `getrusage` |
| libkosix (`kosix/sys.h`) | `kx_proc_info` (lista procesów kursorem) i `kx_sysinfo` |
| netd | `net:/interfaces` ma siódme pole: długość prefiksu adresu |
| testy | `test-cputime` (`userspace/c/tests/cputime.c`) |

## Wynik w QEMU

Sprawdzone 19.12.2026 (KVM, 4 procesory, 4 GB):

| Test | Wynik |
|---|---|
| `java -version` | `openjdk version "27.0.1.1"`, `OpenJDK 64-Bit Server VM (build 27.0.1.1+-kosix, mixed mode)` |
| `jshell` | `System.getProperty("os.name")` → `KosixOS`, `availableProcessors()` → 4 |
| `NetworkInterface.networkInterfaces()` | `eth0 [/10.0.2.15]`, `lo [/127.0.0.1]` |
| `ProcessHandle.current().info()` | użytkownik `kosix`, czas startu i czas CPU |
| `ProcessBuilder` | uruchamianie programów, `inheritIO`, potoki z wyjściem procesu |
| `java Plik.java` | kompilacja w pamięci i uruchomienie (javac w JVM) |
| `kalkulator` | okno przez FFM API, obliczenia |
| `minecraft` | pobranie wersji 26.4.1 przez `HttpClient` z TLS, gra dochodzi do menu głównego |
| `ps` | proces nazywa się `java`, kolumna CPU sumuje 22 wątki |
| `test-cputime` | wszystkie punkty `OK` |

## Ograniczenia

| Brak | Skutek |
|---|---|
| attach API | `jcmd`, `jstack`, `jmap`, `jconsole` nie podłączą się do działającej JVM. Na Linuksie attach budzi JVM sygnałem `SIGQUIT`, a w KosixOS sygnał do innego procesu go zabija. Moduł `jdk.attach` zostaje, bo wymaga go `jdk.jdi`, a tego `jdk.jshell` |
| sygnały do wątków | `tgkill` do innego wątku nic nie robi, więc zamknięcie kanału może nie przerwać wątku platformowego zablokowanego w I/O (wątki wirtualne czekają na I/O w pollerze, więc ich to nie dotyczy) |
| JFR, ZGC, Shenandoah | wyłączone przy budowaniu (wymagają funkcji systemu, których brakuje); dostępne są G1 (domyślny), Parallel, Serial i Epsilon |
| archiwum CDS | brak domyślnego archiwum klas (`-Xshare`), bo przy kompilacji krzyżowej nie da się go wygenerować; start JVM jest przez to wolniejszy |
| `FileStore` | jeden punkt montowania, rozmiary systemu plików niedostępne (KosixOS nie ma `statfs`) |
| `WatchService` | sprawdza zmiany cyklicznie (brak powiadomień o zmianach plików w jądrze) |
| `ProcessHandle.Info.command()` | tylko nazwa procesu (15 znaków), bez argumentów |
| czas CPU | bez podziału na czas użytkownika i jądra (oba warianty zwracają sumę) |
| `javax.sound`, drukowanie, AWT z oknami | brak (`--enable-headless-only`); aplikacje okienkowe Javy korzystają z natywnego okna KosixOS przez FFM API |
| IPv6, `listen`/`accept` | tak jak w całym systemie |

## Jak zmieniać łaty

```sh
# roboczy katalog z repozytorium git
mkdir -p build/ports/patchwork && cd build/ports/patchwork
tar xf ../src/jdk27u-jdk-27.0.1.1-ga.tar.gz && cd jdk27u-jdk-27.0.1.1-ga
git init -q && git add -A && git commit -qm upstream
cp -a ../../../../ports/archiwe/java/overlay/. . && for p in ../../../../ports/archiwe/java/patches/*.patch; do patch -p1 < "$p"; done
# … zmiany, budowanie w build/ports/work/jdk-build …
git diff -- make > ../../../../ports/archiwe/java/patches/0001-kosix-build-system.patch   # i analogicznie 0002–0004
```

Nowe pliki (`git ls-files --others`) kopiuje się do `ports/archiwe/java/overlay` z zachowaniem ścieżek. Pliki wyprowadzone z OpenJDK zachowują nagłówek GPLv2 z wyjątkiem Classpath i prawa autorskie Oracle; pliki napisane od zera mają nagłówek „Copyright (c) 2026, KosixOS contributors” na tej samej licencji.

# Duże porty: środowisko Alpine

Projektów, których nie da się rozsądnie zbudować cross-toolchainem (Servo, Wine, `kosix-fetch`), nie buduje się przepisem `recipe.sh`, tylko własnym skryptem `build.sh`. Skrypt `ports/archiwe/servo/alpine.sh` uruchamia polecenie w kontenerze Alpine Linux (`bwrap`, katalog `build/alpine`, repozytorium zamontowane jako `/kosix`), gdzie dostępne są gotowe pakiety (`apk add`) i natywne kompilatory dla musl:

```sh
ports/archiwe/servo/alpine.sh "apk add build-base && cd /kosix/userspace/archiwe/kosix-fetch && cargo build --release --target x86_64-unknown-linux-musl"
```

Programy zbudowane dla `x86_64-linux-musl` mogą wykonywać surowe wywołania systemowe Linuksa (bez przechodzenia przez funkcje musl). Nakładka musl rejestruje dla nich dyspozytora (`SYS_FOREIGN_ENTRY`): jądro przekazuje takie wywołanie do `__kosix_foreign_syscall`, który tłumaczy je tak samo jak zwykłe wywołania musl.

# Dynamiczne linkowanie

Domyślnie porty linkuje się statycznie. Programy, które ładują wtyczki (`dlopen`) albo dzielą biblioteki, buduje się wrapperem `x86_64-kosix-dynamic-gcc`: interpreterem ELF jest `/lib/ld-musl-x86_64.so.1`, a biblioteki szuka się w `/usr/lib`. Przykład i test: `userspace/c/tests/dynamic` (`test-dynamic`).

```sh
x86_64-kosix-dynamic-gcc -fPIC -shared plugin.c -o libplugin.so
x86_64-kosix-dynamic-gcc main.c -o program -L. -lplugin
```

# LLVM, clang i lld (port `llvm`)

Port buduje LLVM 23.1.5 (ta sama wersja co na hoście) ze źródeł dla KosixOS: `libLLVM.so`, `clang`, `clang++`, `ld.lld` i narzędzia `llvm-*`. Potrzebują go natywny kompilator xore (`-lLLVM`), C i C++ w samym systemie oraz w przyszłości rustc ze źródeł.

## Łata `0001-kosix-target.patch` i `overlay/`

KosixOS jest w LLVM osobnym systemem, tak jak Serenity czy Managarm:

| Plik | Zmiana |
|---|---|
| `llvm/include/llvm/TargetParser/Triple.h`, `TripleName.def` | `Triple::Kosix`, nazwa `kosix`, `isOSKosix()`; triple `x86_64-unknown-kosix` |
| `llvm/include/llvm/ADT/bit.h` | `<endian.h>` dla `__kosix__` |
| `llvm/lib/Support/Unix/Path.inc` | ścieżka programu z `argv[0]` (bez `/proc`), lokalne systemy plików (brak sieciowych) |
| `clang/lib/Basic/Targets/OSTargets.h`, `Targets.cpp` | `KosixTargetInfo`: `__kosix__`, `__unix__`, `wint_t` bez znaku (musl), `_GNU_SOURCE` dla C++ |
| `clang/lib/Lex/InitHeaderSearch.cpp` | ścieżki nagłówków ustala toolchain |
| `clang/lib/Driver/Driver.cpp`, `CMakeLists.txt` | toolchain `Kosix` dla `Triple::Kosix` |
| `overlay/clang/lib/Driver/ToolChains/Kosix.{h,cpp}` | toolchain clang dla KosixOS |

Toolchain clang dla KosixOS:

- nagłówki: `<sysroot>/usr/include`, a dla C++ `<sysroot>/usr/include/c++/<gcc>` (libstdc++ z portu `gcc`);
- linker `ld.lld`;
- domyślnie linkuje dynamicznie przez `/lib/ld-musl-x86_64.so.1`, a z `-static` statycznie (bez PIE, jak `x86_64-kosix-gcc`);
- pliki startowe: `crt1.o`/`Scrt1.o`/`rcrt1.o` i `crti.o`/`crtn.o` z musl, `crtbegin*.o`/`crtend*.o` z `<sysroot>/usr/lib/gcc/x86_64-kosix/<wersja>`;
- biblioteka uruchomieniowa: `libgcc` (statycznie `-lgcc -lgcc_eh`, dynamicznie `-lgcc_s`) i `libstdc++`.

Przepis kopiuje te pliki z `build/cross` do `build/sysroot` i do obrazu (`/usr/lib/gcc/x86_64-kosix/16.2.0`, `/usr/include/c++/16.2.0`).

## Budowanie

`bash ports/build.sh llvm`. CMake z plikiem toolchaina `Kosix`, w wersji z wrapperami `x86_64-kosix-dynamic-gcc/g++`, bo `libLLVM.so` to biblioteka współdzielona i zwykłe wrappery z `-static` by jej nie zlinkowały. Ustawienia:

- `LLVM_TARGETS_TO_BUILD=all`: xore inicjalizuje wszystkie platformy LLVM i w KosixOS też może kompilować na inne systemy;
- `LLVM_HOST_TRIPLE` i `LLVM_DEFAULT_TARGET_TRIPLE` = `x86_64-unknown-kosix`;
- `LLVM_BUILD_LLVM_DYLIB` i `LLVM_LINK_LLVM_DYLIB`;
- bez zlib, zstd, libxml2, terminfo i testów;
- `CMAKE_EXE_LINKER_FLAGS=-Wl,-rpath-link,build/cross/x86_64-kosix/lib`: programy w C linkowane z `libLLVM.so` (np. `clang-fuzzer-dictionary`) muszą znaleźć jej zależności `libstdc++.so.6` i `libgcc_s.so.1`;
- `LLVM_APPEND_VC_REV=OFF`: `clang --version` nie podaje adresu repozytorium git KosixOS.

Narzędzia do tablegen CMake buduje najpierw kompilatorem hosta. Na 4 rdzeniach całość trwa kilka godzin. Wynik trafia do `build/root/usr` (obraz) i do `build/sysroot/usr` (nagłówki i `libLLVM.so` do budowania programów, które go używają).

W obrazie `cc` pozostaje tcc. Port dodaje `clang`, `clang++`, `c++` i `ld` (= `ld.lld`), a w `/usr/lib` `libLLVM.so.23.1` (ok. 160 MiB) i `libclang-cpp.so.23.1` (ok. 75 MiB).

## Natywny kompilator xore (port `xore`)

`bash ports/build.sh xore` buduje kompilator z submodułu `Xore-L` kompilatorem xore z hosta dla `x86_64-unknown-kosix` i linkuje go z `libLLVM.so`. Linkuje przez mały wrapper `x86_64-kosix-dynamic-gcc` z `-rpath-link` do bibliotek C++ cross-toolchainu, bo w `build/sysroot/usr/lib` leży zaślepka `libgcc_s.so.1` z portu `rust`. Do obrazu trafiają `/usr/bin/xore`, biblioteki `core` i `std` w `/usr/lib/xore` i podręcznik `/usr/share/doc/xore/xore-manual.pdf`. W systemie xore linkuje programy przez `clang`.

## Test

W QEMU (obraz `build/xore-test.img`) w terminalu KosixOS:

```text
$ xore --version
xore 0.1.0 (LLVM 23.1.5, selfhost)
$ clang --version
clang version 23.1.5
Target: x86_64-unknown-kosix
$ xore run w.xore
   Compiling w (x86_64-unknown-kosix)
    Finished in 8.68s
xore w KosixOS: 42
$ clang c.c -o c && ./c
clang w KosixOS: 42
```

# Rust

## Target `x86_64-unknown-kosix`

Programy Rust std budują się na własnym targecie KosixOS. Spec leży w `userspace/std/x86_64-unknown-kosix.json`:

| Pole | Wartość | Dlaczego |
|---|---|---|
| `os` | `kosix` | KosixOS to osobny system, nie Linux: crate'y nie mogą wybierać ścieżek linuksowych |
| `env` | `musl` | biblioteka C systemu to musl 1.2.5 (z warstwą KosixOS), więc typy i układ struktur są jak w musl |
| `target-family` | `unix` | API POSIX biblioteki C |
| `llvm-target` | `x86_64-unknown-kosix` | LLVM generuje zwykły ELF; port `llvm` zna `kosix` jako system |
| `linker` | `x86_64-kosix-gcc` | statyczne programy z crt i libc z `build/sysroot` |

Wcześniej target udawał Linuksa (`os = "linux"`). Wtedy std wywoływał linuksowe wywołania systemowe (`futex`, `statx`, `getrandom` przez `syscall()`), które musl tłumaczył na wywołania KosixOS. Teraz std dla KosixOS woła tylko funkcje biblioteki C, a crate'y nie mają już numerów wywołań Linuksa.

## Port `rust-kosix`

`ports/rust-kosix/recipe.sh` robi z kompilatora stable na hoście toolchain rustup o nazwie `kosix`:

1. Kopiuje toolchain stable do `build/rust-kosix` jako twarde linki (bez zajmowania miejsca). Kopia jest prawdziwa tylko dla `lib/rustlib/src`, czyli źródeł biblioteki standardowej.
2. `libc-kosix.py` przerabia `libc` z `library/vendor`:
   - każde `target_os = "linux"` zamienia na `any(target_os = "linux", target_os = "kosix")`, więc kosix dostaje definicje musl;
   - ukrywa dla kosix stałe `SYS_*` i funkcję `syscall()`;
   - czyści sumy kontrolne crate'u.

   `library/Cargo.toml` dostaje `[patch.crates-io] libc`, bo `-Zbuild-std` bierze `libc` z crates.io, a nie z `vendor`.
3. `patches/0001-std-kosix.patch` uczy std systemu `kosix`:

| Miejsce w std | Zmiana |
|---|---|
| `os/kosix` (`fs`, `raw`), `os/mod.rs`, `os/unix/mod.rs` | `std::os::kosix::fs::MetadataExt` i typy surowe (pola `stat` jak w musl) |
| `build.rs` | kosix na liście systemów z pełnym std (bez `restricted_std`) |
| `sys/args/unix.rs` | `argc`/`argv` zapamiętane przy starcie programu |
| `sys/paths/unix.rs` | `current_exe` przez `readlink("/proc/self/exe")`, który obsługuje warstwa musl KosixOS |
| `sys/random/mod.rs` | losowość z funkcji `getrandom()` biblioteki C |
| `sys/io/error/unix.rs` | `errno` przez `__errno_location` (musl) |
| `sys/thread/mod.rs` | nazwy wątków nieobsługiwane (brak takiej funkcji w jądrze) |

   Reszta std idzie ogólnymi ścieżkami unix. Blokady i zmienne warunkowe są na pthreads, bo futeksy przez `syscall()` std stosuje tylko dla Linuksa. Procesy powstają przez `fork`+`exec`, a wątki przez pthreads.
4. Kopiuje spec do `lib/rustlib/x86_64-unknown-kosix/target.json`, więc target działa po nazwie.
5. Pobiera z crates.io crate'y, które wybierają kod według systemu, i uczy je `kosix` (patrz niżej). Wynik trafia do `build/rust-kosix/crates/<nazwa>-<wersja>`.
6. Wykonuje `rustup toolchain link kosix build/rust-kosix`.

`just std` sam przebudowuje toolchain, gdy zmienią się pliki portu albo spec, i wtedy czyści `userspace/std/target/x86_64-unknown-kosix`. Cargo nie śledzi zmian w źródłach std przy `-Zbuild-std`, a bez tego zostałby stary std.

Workspace korzystający z targetu potrzebuje:

```toml
# rust-toolchain.toml
[toolchain]
channel = "kosix"
```

```toml
# .cargo/config.toml
[build]
target = "x86_64-unknown-kosix"

[unstable]
build-std = ["std", "panic_abort"]

[target.x86_64-unknown-kosix]
linker = "../../build/toolchain/bin/x86_64-kosix-gcc"
rustflags = ["-Zunstable-options"]   # własne targety wymagają tej flagi w rustc 1.100
```

```toml
# Cargo.toml
[patch.crates-io]
libc = { path = "../../build/rust-kosix/crates/libc-0.2.191" }
```

Budowanie: `RUSTC_BOOTSTRAP=1 cargo build --release`.

### Crate'y spoza std

Crate z crates.io, który sam sprawdza `target_os`, na nowym systemie albo się nie kompiluje, albo wybiera kod bez obsługi systemu. Port `rust-kosix` trzyma listę takich crate'ów w `recipe.sh`:

- `CRATES` z crates.io: nazwa, wersja, suma sha256 archiwum `.crate` i skrypt przeróbki;
- `GIT_CRATES` z GitHuba: repozytorium, commit i suma archiwum commita.

Przepis pobiera archiwum, sprawdza sumę, rozpakowuje do `build/rust-kosix/crates/<nazwa>-<wersja>` i uruchamia skrypt `ports/rust-kosix/<skrypt>-kosix.py`. Każdy skrypt na koniec czyści `.cargo-checksum.json`, bo cargo odrzuca zmienione pliki crate'u z sumami.

| Crate | Skrypt | Co zmienia |
|---|---|---|
| `libc` 0.2.191 | `libc-kosix` | każde `target_os = "linux"` obejmuje też `kosix` (definicje musl); stałe `SYS_*` i `syscall()` ukryte dla kosix |
| `rustix` 1.1.6 | `rustix-kosix` | backend `libc` (jak dla każdego systemu poza Linuksem); `ioctl` przyjmuje `c_int` jak w musl, bez `FALLOC_FL_NO_HIDE_STALE` |
| `getrandom` 0.2, 0.3, 0.4 | `getrandom-kosix` | kosix obok `hurd`: losowość z funkcji `getrandom()` biblioteki C, `errno` przez `__errno_location` |
| `cap-primitives` 4.0.3 | `cap-primitives-kosix` | kosix na liście systemów bez `O_PATH` i `O_RSYNC` |
| `nix` 0.31, 0.32 | `nix-kosix` | jak `linux-like`. Wywołania `libc::syscall(SYS_…)` idą przez makro `nix_syscall!`: na innych systemach to ten sam `syscall`, na kosix `gettid` bierze się z biblioteki C, a `openat2`, `execveat`, `pivot_root`, `copy_file_range` i moduły jądra zwracają `ENOSYS` |
| `socket2`, `termios`, `libloading` 0.8 i 0.9, `mac_address`, `errno`, `pymath` (git) | `linux-like` | każde `target_os = "linux"` w kodzie i w `Cargo.toml` obejmuje też `kosix`. Te crate'y rozmawiają z systemem tylko przez `libc`, więc kod dla linux-musl pasuje bez zmian |

`crate_edits.py` zawiera wspólne funkcje: `linux_like`, `apply_edits` (zamiana fragmentu, który musi wystąpić dokładnie raz, inaczej przepis przerywa pracę) i `forget_checksums`.

Program, który korzysta z przerobionych crate'ów, wskazuje je w swoim `Cargo.toml`. Kilka wersji tego samego crate'u dostaje osobne klucze z `package`:

```toml
[patch.crates-io]
nix = { path = "../../build/rust-kosix/crates/nix-0.32.0" }
nix_031 = { package = "nix", path = "../../build/rust-kosix/crates/nix-0.31.4" }

[patch."https://github.com/RustPython/pymath.git"]
pymath = { path = "../../build/rust-kosix/crates/pymath-2e5a45b9c0f7" }
```

Nowy crate dodajesz tak:

1. Dopisz wiersz w `CRATES` (suma jest w `Cargo.lock` programu, pole `checksum`).
2. Wybierz skrypt. `linux-like` wystarcza, gdy crate woła tylko funkcje `libc`. Gdy woła `libc::syscall` albo zakłada pliki Linuksa (`/proc/self/fd`), napisz własny skrypt na wzór `nix-kosix.py` lub `rustix-kosix.py`.
3. Dodaj wpis `[patch]` w programie.

### Ograniczenia

- Crate'y, które same sprawdzają `target_os`, trzeba uczyć `kosix` (patrz „Crate'y spoza std”). Lista obejmuje dziś wszystko, czego potrzebują `userspace/std` i RustPython.
- Wersja crate'u w `[patch]` musi zgadzać się z `Cargo.lock` programu. Po `cargo update` trzeba dopisać nowe wersje do `CRATES`.
- Kompilator to wciąż binarka stable z hosta. Target jest zewnętrzny (JSON), a std budowane przez `-Zbuild-std` (`RUSTC_BOOTSTRAP=1`). Kolejny krok to rustc zbudowany ze źródeł z targetem `kosix` wbudowanym w `rustc_target`. Wtedy rustc i cargo w obrazie (port `rust`, dziś oficjalne binarki musl) zastąpi port ze źródeł.

### Test

Cały workspace `userspace/std` (`hello-std`, `egui-demo`, `cube-app-meneger`, `egui`/`eframe` z `rt` w trybie `hosted`) buduje się na tym targecie. `cube-app-meneger` uruchomiony w QEMU czyta `sys:/hostname` i argumenty.

## rustc i cargo w systemie

Port `rust` umieszcza w obrazie oficjalne binarki rustc i cargo dla musl wraz z `~/.cargo/config.toml`, więc `cargo build` i `cargo run` działają w samym KosixOS. Jest to port bazowy: `just iso` dobudowuje go, jeśli go brakuje. To nadal binarki linuksowe (patrz „Porty przeniesione z udawanego Linuksa”), do zastąpienia rustc zbudowanym ze źródeł z targetem `kosix`.

# RustPython (port `rustpython`)

RustPython to interpreter Pythona 3 napisany w Ruście. Jego źródła są w `userspace/RustPython`. Port buduje go na własnym celu `x86_64-unknown-kosix` toolchainem `kosix` (port `rust-kosix`), bez udawania Linuksa. W obrazie daje:

| Plik | Co to jest |
|---|---|
| `/usr/bin/rustpython` | interpreter: statyczny ELF, ok. 26 MiB po `strip` |
| `/usr/bin/python3`, `/usr/bin/python` | dowiązania do `rustpython` |
| `/usr/lib/rustpython` | biblioteka standardowa Pythona (`Lib/` bez `test`, `idlelib`, `tkinter`, `turtledemo`), ok. 15 MiB |

## Budowanie

```sh
just ports rustpython     # bash ports/build.sh rustpython
```

Przepis `ports/archiwe/rustpython/recipe.sh`:

1. Jeśli trzeba, buduje toolchain `kosix`.
2. Wykonuje `cargo +kosix build --release --target x86_64-unknown-kosix -Zbuild-std=std,panic_abort`. Funkcje: `malachite-bigint`, `threading`, `stdlib`, `stdio`, `importlib`, `host_env`, `doc`, `ucd_3_2_0`, bez `ssl` i `mimalloc`.
3. `BUILDTIME_RUSTPYTHONPATH=/usr/lib/rustpython` wpisuje do programu ścieżkę biblioteki standardowej, więc interpreter nie potrzebuje zmiennej `RUSTPYTHONPATH`.
4. Kopiuje binarkę (po `x86_64-kosix-strip`) i `Lib/` do `build/root`.

Pierwsze budowanie trwa ok. 25 minut na 4 rdzeniach, kolejne kilka sekund (`build/rustpython-target`).

## Zmiany dla KosixOS

| Miejsce | Zmiana |
|---|---|
| `Cargo.toml` (`[patch.crates-io]`, `[patch."…pymath.git"]`) | crate'y przerobione przez port `rust-kosix` (`libc`, `rustix`, `getrandom` ×3, `cap-primitives`, `nix` ×2, `socket2`, `termios`, `libloading` ×2, `mac_address`, `errno`, `pymath`) |
| `crates/vm/src/stdlib/sys.rs` | `sys.platform == "kosix"` |
| `crates/host_env/src/posix.rs` | zamykanie deskryptorów przy `fork`+`exec` pętlą po numerach, bo KosixOS nie ma katalogu `/proc/self/fd` |
| `crates/host_env/src/socket.rs` | `SOMAXCONN` z biblioteki C (jak na Linuksie), bez zapasowej definicji |

Moduły Pythona, które sprawdzają `sys.platform == "linux"`, wybierają na KosixOS ogólną ścieżkę POSIX.

## Test

`python3 -c 'print(2**100)'` i skrypt z testami w QEMU (obraz `build/xore-test.img`). Wynik w terminalu KosixOS:

```text
1267650600228229401496703205376
py 3.15.0.alpha kosix posix
math 1.4142135623730951 328350
json {"a": [1, 2.5, null], "ok": true}
re ['1', '22', '333']
os /root True True
file zapis
thread [42]
random True time True
subprocess 0 4 platform kosix
```

Sprawdzone: liczby całkowite dowolnej wielkości, `math`, `json`, `re`, `os.getcwd`/`listdir`/`getpid`, zapis i odczyt pliku, `threading`, `random` (przez `getrandom()`), `time` i `subprocess.run(["nproc"])` z przechwyceniem wyjścia.

## Ograniczenia

- Brak `ssl`/`hashlib` z OpenSSL: KosixOS nie ma jeszcze TLS.
- Pierwsze `import` modułu kompiluje plik `.py`, więc start z dużą liczbą importów jest wolniejszy niż w CPythonie.
- `ctypes` ładuje biblioteki przez `dlopen` z dynamicznego linkera musl. Interpreter jest statyczny, więc `ctypes.CDLL` nie działa.

# Stan portów

| Port | Stan | Uwagi |
|---|---|---|
| `musl`, `binutils`, `gcc`, `toolchain` | działa | target `x86_64-kosix`: C i C++ z libstdc++, podstawa wszystkich portów |
| `ncurses`, `vim` | działa | |
| `nvim` (+ `libuv`, `lua51`, `lpeg`, `luv`, `msgpack`, `unibilium`, `libvterm`, `treesitter`) | działa | libuv z łatą backendu posix-poll |
| `tinycc` | działa | `cc` w systemie, kompiluje programy z `libkosix` |
| `libkosix`, `sys` | działa | biblioteki C i C++ systemu, testy `test-*`, gra `krypta`, `sysgallery` |
| `rust` | działa | rustc i cargo w systemie |
| `rust-kosix` | działa | toolchain rustup `kosix`: std i crate'y z `target_os = "kosix"` |
| `rustpython` | działa | Python 3 (`python3`) na własnym celu KosixOS |
| `llvm` | działa | LLVM 23, clang, lld dla KosixOS; `clang` kompiluje i linkuje programy w samym systemie |
| `xore` | działa | kompilator xore działający w KosixOS (`xore build`, `xore run`) |
| `java` | działa | OpenJDK 27 zbudowany ze źródeł dla KosixOS: `java`, `javac`, `jshell` (`--execution local`), `jar`, `javap`; patrz [OpenJDK](#openjdk-port-java) |
| `minecraft` | działa | `ports/archiwe/minecraft`: SDL3 z backendem `kosix`, OpenAL, nakładka glibc |
| `ffmpeg`, `vlc-kosix` | w budowie | moduły VLC: obraz przez `kx_window`, dźwięk do `audio:pcm` |
| `servo` | w budowie | `ports/archiwe/servo/build.sh`, budowany w środowisku Alpine; potrzebuje TLS, renderowania GL, pełnego libstdc++ |
| `wine` | eksperymentalny | `ports/archiwe/wine/build.sh`: Wine z pakietów Alpine i własny loader |

# Ograniczenia, które trzeba znać

| Brak | Skutek dla portu | Obejście |
|---|---|---|
| asynchroniczne sygnały (`kill`/`tkill` między wątkami) | programy przerywające wątki sygnałem nie działają | flagi i futeksy zamiast sygnałów |
| copy-on-write przy `fork` | `fork` dużego procesu kopiuje całą pamięć | `posix_spawn` zamiast `fork`+`exec` |
| mapowanie plików na żądanie (page cache) | `mmap` pliku wczytuje go od razu | czytanie przez `read` |
| `listen`/`accept`, IPv6, TLS | brak serwerów sieciowych i HTTPS | klient TCP/UDP działa |
| `timer_create`, `setpgid` | | wyłączać w `configure` (`ac_cv_*`) |

Lista zmienia się szybko: aktualny stan fundamentów systemu jest w `TODO.md`. Każdą nową funkcję warstwy musl sprawdzaj programem testowym w `userspace/c/tests` (wzorem `threads`, `pipes`, `fork`, `signals`, `net`).

# Licencje portów

Port zachowuje licencję oryginału. Łaty i nakładki w `ports/` są częścią KosixOS. Nie umieszczaj w repozytorium plików, których licencja nie pozwala na redystrybucję (np. plików gry Minecraft: launcher `minecraft.jar pobierz` pobiera je tylko do własnego obrazu).
