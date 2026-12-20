# Jądro „Hello, world!” w xore (Limine)

Najmniejsze jądro systemu: bootloader [Limine](https://github.com/limine-bootloader/limine)
ładuje je w trybie 64-bitowym, a ono rysuje powitanie na ekranie i wypisuje je na port szeregowy.

```sh
kernel/build.sh            # build/kernel.elf i build/xore-kernel.iso (BIOS + UEFI)
kernel/build.sh run        # uruchomienie w QEMU
kernel/build.sh run-uefi   # w QEMU z UEFI (OVMF)
```

Obraz `.iso` można też nagrać na pendrive (`dd`) i uruchomić na prawdziwym komputerze.

## Pliki

| plik                   | co to jest                                                      |
|------------------------|-----------------------------------------------------------------|
| `main.xore`            | jądro: sprawdza odpowiedzi Limine, rysuje ekran, pisze na COM1  |
| `screen.xro`           | rysowanie: piksele, prostokąty, gradient, tekst, liczby         |
| `font.xro`             | czcionka 8x16 (ASCII), wygenerowana przez `make_font.py`        |
| `lib/limine/lib.xrh`   | biblioteka `limine` — deklaracje funkcji dla xore               |
| `lib/limine/limine.c`  | jej kod w C, kompilowany do `lib.xrb` (bitcode LLVM)            |
| `linker.ld`            | układ w pamięci: górna połowa (0xffffffff80000000)              |
| `limine.conf`          | konfiguracja bootloadera                                        |
| `build.sh`             | budowanie: klej C → `.xrb`, xore → `.elf`, obraz płyty, QEMU    |

## Co jest w C, a co w xore

W xore jest całe jądro. W C (`limine.c`, ok. 100 linii) jest tylko to, czego xore jeszcze
nie potrafi wyrazić:

- **żądania protokołu Limine** — zmienne globalne z magicznymi numerami, do których bootloader
  wpisuje odpowiedzi (np. adres ekranu); xore nie ma zmiennych globalnych,
- **punkt wejścia** — włącza SSE (rejestry `cr0`/`cr4`) i skacze do `_start` z xore,
- **instrukcje procesora** — zapis pod adres w pamięci, porty `in`/`out`, `hlt`.

To ten sam mechanizm, którym xore korzysta z dowolnej biblioteki C: nagłówek `lib.xrh`
z deklaracjami `extern fn` i skompilowany kod `lib.xrb` obok.

## Jak to działa

1. `xore build main.xore --emit elf --linker-script linker.ld` buduje jądro bez `std`
   (jest tylko `core`). Kod `.elf` jest relokowalny (PIC) i dla ogólnego procesora x86-64,
   więc działa pod adresem z `linker.ld` i na każdym komputerze.
2. Limine znajduje w pliku żądania (`.limine_requests`), mapuje jądro, wypełnia odpowiedzi
   i skacze do `limine_entry` (żądanie punktu wejścia), a ta do `_start` → `main`.
3. `main` nie wraca: na końcu zatrzymuje procesor (`halt_forever`).
