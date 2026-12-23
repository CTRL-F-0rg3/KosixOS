---
title: fsd, pliki i dyski
subtitle: System plików KosixFS, partycja startowa i instalator z nośnika live.
kicker: Komponent · Dyski
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/fsd`, biblioteki `userspace/kosixfs` i `userspace/kfat` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `blk` |
| Udostępnia | schematy `file:`, `boot:`, a w trybie live także `install:` |
| Ustawienia | brak |

Ścieżka bez nazwy schematu, na przykład `/etc/passwd`, to `file:/etc/passwd`.

# Wybór dysku

`fsd` sprawdza dyski w kolejności: nośnik live w RAM, dyski do zapisu, dyski tylko do odczytu. Pierwsza partycja (albo cały dysk) z KosixFS staje się `file:`. Pierwsza partycja FAT na tym samym dysku staje się `boot:`.

W trybie live dyski fizyczne są tylko do odczytu, więc praca z pendrive'a niczego na nich nie zmienia.

# Schematy

| Schemat | System plików | Zapis | Uwagi |
|---|---|---|---|
| `file:` | KosixFS | tak | prawa, właściciele, grupy |
| `boot:` | FAT12/16/32 | nie | jądro i programy startowe |
| `install:` | brak | tylko `start` | instalator, tylko live |

`file:?` podaje stan dysku: rozmiar, wolne miejsce, liczbę i-węzłów.

## Prawa

- Na każdym katalogu w ścieżce potrzebne jest prawo wejścia (`x`).
- Nowy plik ma `0644`, a katalog `0755`. Nie ma `umask`.
- `chmod` może właściciel i root. `chown` na innego użytkownika tylko root.
- W katalogu z bitem sticky (`/tmp`, `1777`) plik usuwa tylko jego właściciel.
- W katalogu z setgid nowe pliki dostają grupę katalogu.
- Bit setuid nie działa, zobacz [authd](authd.md).

## Kiedy dane są na dysku

Zmiany trafiają do pamięci podręcznej (512 bloków, 2 MiB). Zapis na dysk następuje przy `fsync`, przy zamknięciu zmienionego pliku oraz po utworzeniu katalogu, usunięciu, zmianie nazwy i zmianie praw.

# KosixFS

Bloki 4 KiB, i-węzły 128 bajtów, nazwy do 255 bajtów. Układ partycji:

| Część | Zawartość |
|---|---|
| blok 0 | superblok, znacznik `KOSIXFS1` |
| mapa bloków | jeden bit na blok |
| mapa i-węzłów | jeden bit na i-węzeł |
| tablica i-węzłów | prawa, właściciel, rozmiar, czasy, adresy bloków |
| dane | pliki i katalogi |

Plik ma 12 adresów bezpośrednich, blok pośredni i podwójnie pośredni, co daje największy plik ok. 4 GiB. I-węzłów jest cztery razy mniej niż bloków, jeden na 16 KiB dysku.

Obraz tworzy na komputerze narzędzie `mkkosixfs`:

```sh
mkkosixfs <obraz> <offset> <rozmiar> <katalog> [plik=ścieżka …]
```

Ustawia też właścicieli katalogów domowych na podstawie `/etc/passwd`, prawa `/etc/shadow` i `/tmp`. Zwykle uruchamia je `just img`.

# Instalator

| Plik | Działanie |
|---|---|
| `install:/disks` | dyski, na które można instalować: numer, rodzaj, MiB, wymienny, model |
| `install:/start` | zapis żądania i zamknięcie pliku zaczyna instalację; root albo `wheel` |
| `install:/status` | `state`, `done`, `total`, `message` |

Żądanie to linie `klucz=wartość`: `device`, `user`, `name`, `password`, `root`, `hostname`, `lang`, `autologin`. Hasła podaje się jako gotowe skróty z `accounts::hash_password`.

Instalacja zakłada nową tablicę partycji, kopiuje partycje startowe, formatuje resztę dysku jako KosixFS, kopiuje system i zapisuje konta. Praca idzie małymi krokami, więc system live dalej odpowiada.

> **Ostrzeżenie:** instalacja kasuje cały wybrany dysk. Zapis do `install:/start` nie pyta o potwierdzenie, bo to rola programu, który go wywołuje.

Program okienkowy instalatora jest w archiwum, więc dziś nie ma gotowego interfejsu. Nowy ma powstać w `xore-apps/apps/installer`.

# Diagnostyka

| Wpis | Znaczenie |
|---|---|
| `[fsd] file: KosixFS na …` | system plików działa |
| `[fsd] brak dysku` | jądro nie znalazło żadnego dysku |
| `[fsd] nic do obsłużenia` | dyski są, ale bez KosixFS i FAT |

# Ograniczenia

- **Nie ma dziennika ani programu naprawczego.** Zanik zasilania w trakcie zapisu może zostawić niespójne mapy albo katalogi.
- Montowany jest jeden system plików KosixFS. Drugi dysk nie pojawi się w plikach.
- Nie ma dowiązań symbolicznych ani twardych.
- Plik otwarty z `boot:` jest wczytywany do pamięci w całości.
- `install:` wciąż zapisuje ustawienie `autologin` do `greeter.conf`, którego nic już nie czyta.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| prawa i operacje na plikach | `fsd/src/file.rs` |
| kolejność szukania dysków | `fsd/src/main.rs`, `device_order` |
| przebieg instalacji | `fsd/src/install.rs` |
| format dysku | `kosixfs/src/lib.rs`; zmień wtedy znacznik, żeby stare dyski nie były czytane błędnie |

Testy na komputerze: `cd userspace && cargo test -p kosixfs --lib --target x86_64-unknown-linux-gnu`.
